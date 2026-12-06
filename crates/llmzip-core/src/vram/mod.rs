//! EXPERIMENTAL 0.3.0 CE: API skeleton + MockVramBackend only; not wired into any inference backend. See ADR-0002 (Proposed).
//!
//! Provides bounded VRAM execution for large LLMs on consumer GPUs (e.g. 8GB VRAM)
//! by streaming weights layer-by-layer without intermediate disk storage.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use crate::error::{LlmZipError, Result};
use crate::hasher::StreamingSha256;

/// Default maximum usable VRAM budget for 8 GB GPUs (6.0 GB ceiling).
pub const DEFAULT_MAX_VRAM_BYTES: usize = 6 * 1024 * 1024 * 1024;
/// Default maximum host pinned staging buffer (512 MiB ceiling).
pub const DEFAULT_MAX_HOST_PINNED_BYTES: usize = 512 * 1024 * 1024;

/// Tracks and enforces strict VRAM and host pinned memory budgets per ADR-0002.
#[derive(Debug, Clone)]
pub struct VramBudget {
    max_vram_bytes: usize,
    max_host_pinned_bytes: usize,
    allocated_vram: Arc<Mutex<usize>>,
    allocated_host_pinned: Arc<Mutex<usize>>,
}

impl Default for VramBudget {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_VRAM_BYTES, DEFAULT_MAX_HOST_PINNED_BYTES)
    }
}

impl VramBudget {
    pub fn new(max_vram_bytes: usize, max_host_pinned_bytes: usize) -> Self {
        Self {
            max_vram_bytes,
            max_host_pinned_bytes,
            allocated_vram: Arc::new(Mutex::new(0)),
            allocated_host_pinned: Arc::new(Mutex::new(0)),
        }
    }

    /// Attempts to allocate device VRAM within the bounded ceiling.
    pub fn try_allocate_vram(&self, size: usize) -> Result<()> {
        let mut allocated = self
            .allocated_vram
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let next = allocated
            .checked_add(size)
            .ok_or_else(|| LlmZipError::VramError {
                reason: format!("VRAM allocation size overflow: {} + {}", *allocated, size),
            })?;
        if next > self.max_vram_bytes {
            return Err(LlmZipError::VramError {
                reason: format!(
                    "VRAM budget exceeded: requested {} bytes, currently allocated {} / {} bytes",
                    size, *allocated, self.max_vram_bytes
                ),
            });
        }
        *allocated = next;
        Ok(())
    }

    /// Releases device VRAM.
    pub fn release_vram(&self, size: usize) {
        let mut allocated = self
            .allocated_vram
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *allocated = allocated.saturating_sub(size);
    }

    /// Attempts to allocate host pinned memory within the bounded ceiling.
    pub fn try_allocate_host_pinned(&self, size: usize) -> Result<()> {
        let mut allocated = self
            .allocated_host_pinned
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let next = allocated
            .checked_add(size)
            .ok_or_else(|| LlmZipError::VramError {
                reason: format!(
                    "Host pinned allocation size overflow: {} + {}",
                    *allocated, size
                ),
            })?;
        if next > self.max_host_pinned_bytes {
            return Err(LlmZipError::VramError {
                reason: format!(
                    "Host pinned buffer exceeded: requested {} bytes, currently allocated {} / {} bytes",
                    size, *allocated, self.max_host_pinned_bytes
                ),
            });
        }
        *allocated = next;
        Ok(())
    }

    /// Releases host pinned memory.
    pub fn release_host_pinned(&self, size: usize) {
        let mut allocated = self
            .allocated_host_pinned
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *allocated = allocated.saturating_sub(size);
    }

    pub fn current_vram_usage(&self) -> usize {
        *self
            .allocated_vram
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    pub fn current_host_pinned_usage(&self) -> usize {
        *self
            .allocated_host_pinned
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }
}

/// A handle to an allocated device memory slot.
#[derive(Debug, Clone)]
pub struct DeviceMemorySlot {
    pub id: usize,
    pub size: usize,
    pub buffer: Vec<u8>,
}

/// Abstract hardware backend trait for device allocation and asynchronous H2D transfers.
pub trait VramBackend: Send + Sync {
    fn allocate(&self, size: usize) -> Result<DeviceMemorySlot>;
    fn free(&self, slot: DeviceMemorySlot) -> Result<()>;
    fn copy_h2d(&self, host_buf: &[u8], slot: &mut DeviceMemorySlot, offset: usize) -> Result<()>;
    fn synchronize(&self) -> Result<()>;
}

/// In-memory simulation of a GPU device backend for portable testing and non-CUDA environments.
#[derive(Debug, Default)]
pub struct MockVramBackend {
    next_id: Mutex<usize>,
    active_allocations: Mutex<HashMap<usize, usize>>,
}

impl MockVramBackend {
    pub fn new() -> Self {
        Self {
            next_id: Mutex::new(1),
            active_allocations: Mutex::new(HashMap::new()),
        }
    }

    pub fn active_count(&self) -> usize {
        self.active_allocations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }
}

impl VramBackend for MockVramBackend {
    fn allocate(&self, size: usize) -> Result<DeviceMemorySlot> {
        let mut id_guard = self.next_id.lock().unwrap_or_else(|e| e.into_inner());
        let slot_id = *id_guard;
        *id_guard = id_guard.saturating_add(1);

        self.active_allocations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(slot_id, size);
        Ok(DeviceMemorySlot {
            id: slot_id,
            size,
            buffer: vec![0u8; size],
        })
    }

    fn free(&self, slot: DeviceMemorySlot) -> Result<()> {
        self.active_allocations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&slot.id);
        Ok(())
    }

    fn copy_h2d(&self, host_buf: &[u8], slot: &mut DeviceMemorySlot, offset: usize) -> Result<()> {
        let end = offset
            .checked_add(host_buf.len())
            .ok_or_else(|| LlmZipError::VramError {
                reason: format!(
                    "H2D transfer offset overflow: {} + {}",
                    offset,
                    host_buf.len()
                ),
            })?;
        if end > slot.size {
            return Err(LlmZipError::VramError {
                reason: format!(
                    "H2D transfer out of bounds: offset {} + size {} > slot size {}",
                    offset,
                    host_buf.len(),
                    slot.size
                ),
            });
        }
        slot.buffer[offset..end].copy_from_slice(host_buf);
        Ok(())
    }

    fn synchronize(&self) -> Result<()> {
        Ok(())
    }
}

/// Verification gate protecting in-VRAM slots from being exposed to compute kernels before checksum verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateState {
    Locked,
    Verified,
}

#[derive(Debug)]
pub struct InVramCommitGate {
    state: GateState,
    slot_id: usize,
}

impl InVramCommitGate {
    pub fn new(slot_id: usize) -> Self {
        Self {
            state: GateState::Locked,
            slot_id,
        }
    }

    pub fn lock(&mut self) {
        self.state = GateState::Locked;
    }

    pub fn verify(&mut self) {
        self.state = GateState::Verified;
    }

    pub fn verify_sha256(&mut self, data: &[u8], expected_hex: &str) -> Result<()> {
        let mut hasher = StreamingSha256::new();
        hasher.update(data);
        let actual_hex = hasher.finalize_hex();
        if actual_hex != expected_hex {
            self.state = GateState::Locked;
            return Err(LlmZipError::VramError {
                reason: format!(
                    "InVramCommitGate SHA-256 mismatch on slot {}: expected {}, got {}",
                    self.slot_id, expected_hex, actual_hex
                ),
            });
        }
        self.state = GateState::Verified;
        Ok(())
    }

    pub fn state(&self) -> GateState {
        self.state
    }

    pub fn assert_executable(&self) -> Result<()> {
        if self.state != GateState::Verified {
            return Err(LlmZipError::VramError {
                reason: format!(
                    "InVramCommitGate violation: Slot {} is locked and unverified",
                    self.slot_id
                ),
            });
        }
        Ok(())
    }
}

/// RAII Drop Guard guaranteeing zero VRAM leaks upon function return, abort, or panic.
pub struct VramDropGuard<B: VramBackend> {
    slot: Option<DeviceMemorySlot>,
    backend: Arc<B>,
    budget: Option<VramBudget>,
}

impl<B: VramBackend> VramDropGuard<B> {
    pub fn new(slot: DeviceMemorySlot, backend: Arc<B>, budget: Option<VramBudget>) -> Self {
        Self {
            slot: Some(slot),
            backend,
            budget,
        }
    }

    pub fn slot(&self) -> &DeviceMemorySlot {
        self.slot.as_ref().expect("Slot must be valid")
    }

    pub fn slot_mut(&mut self) -> &mut DeviceMemorySlot {
        self.slot.as_mut().expect("Slot must be valid")
    }

    pub fn take(mut self) -> DeviceMemorySlot {
        self.slot.take().expect("Slot must be valid")
    }
}

impl<B: VramBackend> Drop for VramDropGuard<B> {
    fn drop(&mut self) {
        if let Some(slot) = self.slot.take() {
            let size = slot.size;
            let _ = self.backend.free(slot);
            if let Some(b) = &self.budget {
                b.release_vram(size);
            }
        }
    }
}

/// Identifies the active buffer in the dual-buffered Ping-Pong pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PingPongSlot {
    Ping,
    Pong,
}

/// Dual-buffered streaming pipeliner overlapping Layer N forward execution with Layer N+1 H2D prefetch.
pub struct LayerStreamPipeliner<B: VramBackend> {
    backend: Arc<B>,
    budget: VramBudget,
    ping: Option<DeviceMemorySlot>,
    pong: Option<DeviceMemorySlot>,
    ping_gate: InVramCommitGate,
    pong_gate: InVramCommitGate,
    active_slot: PingPongSlot,
    slot_size: usize,
}

impl<B: VramBackend> LayerStreamPipeliner<B> {
    pub fn new(backend: Arc<B>, budget: VramBudget, slot_size: usize) -> Result<Self> {
        let total_size = slot_size
            .checked_mul(2)
            .ok_or_else(|| LlmZipError::VramError {
                reason: format!("Slot size overflow: {} * 2", slot_size),
            })?;
        budget.try_allocate_vram(total_size)?;

        let ping = match backend.allocate(slot_size) {
            Ok(s) => s,
            Err(e) => {
                budget.release_vram(total_size);
                return Err(e);
            }
        };
        let pong = match backend.allocate(slot_size) {
            Ok(s) => s,
            Err(e) => {
                let _ = backend.free(ping);
                budget.release_vram(total_size);
                return Err(e);
            }
        };

        let mut ping_gate = InVramCommitGate::new(ping.id);
        let pong_gate = InVramCommitGate::new(pong.id);
        // Initial ping slot starts verified for empty/initial layer; prefetched layers must pass gate.
        ping_gate.verify();

        Ok(Self {
            backend,
            budget,
            ping: Some(ping),
            pong: Some(pong),
            ping_gate,
            pong_gate,
            active_slot: PingPongSlot::Ping,
            slot_size,
        })
    }

    /// Returns the currently active slot after enforcing `InVramCommitGate`.
    pub fn active_slot(&self) -> Result<&DeviceMemorySlot> {
        match self.active_slot {
            PingPongSlot::Ping => {
                self.ping_gate.assert_executable()?;
                Ok(self.ping.as_ref().unwrap())
            }
            PingPongSlot::Pong => {
                self.pong_gate.assert_executable()?;
                Ok(self.pong.as_ref().unwrap())
            }
        }
    }

    /// Prefetches next layer weights into the inactive staging slot and verifies integrity.
    pub fn prefetch_next_layer(&mut self, weights: &[u8]) -> Result<()> {
        let (inactive, gate) = match self.active_slot {
            PingPongSlot::Ping => (self.pong.as_mut().unwrap(), &mut self.pong_gate),
            PingPongSlot::Pong => (self.ping.as_mut().unwrap(), &mut self.ping_gate),
        };
        gate.lock();
        self.backend.copy_h2d(weights, inactive, 0)?;
        let mut hasher = StreamingSha256::new();
        hasher.update(weights);
        let expected_hex = hasher.finalize_hex();
        gate.verify_sha256(&inactive.buffer[..weights.len()], &expected_hex)?;
        Ok(())
    }

    /// Swaps the active slot to the prefetched layer and synchronizes the stream.
    pub fn advance_layer(&mut self) -> Result<()> {
        self.backend.synchronize()?;
        let next_slot = match self.active_slot {
            PingPongSlot::Ping => {
                self.pong_gate.assert_executable()?;
                PingPongSlot::Pong
            }
            PingPongSlot::Pong => {
                self.ping_gate.assert_executable()?;
                PingPongSlot::Ping
            }
        };
        self.active_slot = next_slot;
        Ok(())
    }
}

impl<B: VramBackend> Drop for LayerStreamPipeliner<B> {
    fn drop(&mut self) {
        if let Some(slot) = self.ping.take() {
            let _ = self.backend.free(slot);
        }
        if let Some(slot) = self.pong.take() {
            let _ = self.backend.free(slot);
        }
        self.budget.release_vram(self.slot_size.saturating_mul(2));
    }
}

/// LRU cache for MoE Top-2 dynamically routed expert weights in VRAM.
pub struct ExpertVramCache<B: VramBackend> {
    backend: Arc<B>,
    budget: VramBudget,
    capacity: usize,
    expert_size: usize,
    slots: HashMap<usize, (DeviceMemorySlot, InVramCommitGate)>,
    lru_order: VecDeque<usize>,
}

impl<B: VramBackend> ExpertVramCache<B> {
    pub fn new(backend: Arc<B>, budget: VramBudget, capacity: usize, expert_size: usize) -> Self {
        Self {
            backend,
            budget,
            capacity,
            expert_size,
            slots: HashMap::new(),
            lru_order: VecDeque::new(),
        }
    }

    /// Retrieves an expert from cache or allocates and copies weights from host staging.
    pub fn get_or_load(&mut self, expert_id: usize, weights: &[u8]) -> Result<&DeviceMemorySlot> {
        if self.capacity == 0 {
            return Err(LlmZipError::VramError {
                reason: "ExpertVramCache capacity cannot be zero".to_string(),
            });
        }
        if weights.len() != self.expert_size {
            return Err(LlmZipError::VramError {
                reason: format!(
                    "Expert {} payload size {} does not match configured expert_size {}",
                    expert_id,
                    weights.len(),
                    self.expert_size
                ),
            });
        }

        if self.slots.contains_key(&expert_id) {
            self.lru_order.retain(|&id| id != expert_id);
            self.lru_order.push_back(expert_id);
            let (slot, gate) = self.slots.get(&expert_id).unwrap();
            gate.assert_executable()?;
            return Ok(slot);
        }

        // Cache miss: Evict LRU if at capacity
        if self.slots.len() >= self.capacity {
            if let Some(evicted_id) = self.lru_order.pop_front() {
                if let Some((slot, _)) = self.slots.remove(&evicted_id) {
                    let free_res = self.backend.free(slot);
                    self.budget.release_vram(self.expert_size);
                    free_res?;
                }
            }
        }

        self.budget.try_allocate_vram(self.expert_size)?;
        let mut slot = match self.backend.allocate(self.expert_size) {
            Ok(s) => s,
            Err(e) => {
                self.budget.release_vram(self.expert_size);
                return Err(e);
            }
        };

        if let Err(e) = self.backend.copy_h2d(weights, &mut slot, 0) {
            let _ = self.backend.free(slot);
            self.budget.release_vram(self.expert_size);
            return Err(e);
        }

        let mut gate = InVramCommitGate::new(slot.id);
        let mut hasher = StreamingSha256::new();
        hasher.update(weights);
        let expected_hex = hasher.finalize_hex();
        if let Err(e) = gate.verify_sha256(&slot.buffer, &expected_hex) {
            let _ = self.backend.free(slot);
            self.budget.release_vram(self.expert_size);
            return Err(e);
        }

        self.slots.insert(expert_id, (slot, gate));
        self.lru_order.push_back(expert_id);

        Ok(&self.slots.get(&expert_id).unwrap().0)
    }
}

impl<B: VramBackend> Drop for ExpertVramCache<B> {
    fn drop(&mut self) {
        for (_, (slot, _)) in self.slots.drain() {
            let _ = self.backend.free(slot);
            self.budget.release_vram(self.expert_size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vram_budget_limits_and_release() {
        let budget = VramBudget::new(1024, 256);
        assert_eq!(budget.current_vram_usage(), 0);

        assert!(budget.try_allocate_vram(512).is_ok());
        assert_eq!(budget.current_vram_usage(), 512);

        // Exceed budget
        assert!(budget.try_allocate_vram(600).is_err());
        assert_eq!(budget.current_vram_usage(), 512);

        // Overflow protection
        assert!(budget.try_allocate_vram(usize::MAX).is_err());
        assert_eq!(budget.current_vram_usage(), 512);

        budget.release_vram(512);
        assert_eq!(budget.current_vram_usage(), 0);
    }

    #[test]
    fn test_commit_gate_protection() {
        let mut gate = InVramCommitGate::new(42);
        assert_eq!(gate.state(), GateState::Locked);
        assert!(gate.assert_executable().is_err());

        gate.verify();
        assert_eq!(gate.state(), GateState::Verified);
        assert!(gate.assert_executable().is_ok());
    }

    #[test]
    fn test_raii_vram_drop_guard() {
        let backend = Arc::new(MockVramBackend::new());
        let budget = VramBudget::new(1024, 256);
        budget.try_allocate_vram(256).unwrap();

        {
            let slot = backend.allocate(256).unwrap();
            let _guard = VramDropGuard::new(slot, backend.clone(), Some(budget.clone()));
            assert_eq!(backend.active_count(), 1);
            assert_eq!(budget.current_vram_usage(), 256);
        }

        // Drop guard must release backend allocation and budget
        assert_eq!(backend.active_count(), 0);
        assert_eq!(budget.current_vram_usage(), 0);
    }

    #[test]
    fn test_layer_stream_pipeliner_ping_pong() {
        let backend = Arc::new(MockVramBackend::new());
        let budget = VramBudget::new(2048, 512);
        let mut pipeliner =
            LayerStreamPipeliner::new(backend.clone(), budget.clone(), 512).unwrap();

        assert_eq!(budget.current_vram_usage(), 1024);
        assert_eq!(pipeliner.active_slot().unwrap().id, 1);

        // Cannot advance before prefetching and verifying next layer
        assert!(pipeliner.advance_layer().is_err());

        // Prefetch Layer 1 into Pong
        let dummy_layer1 = vec![0xAA; 512];
        pipeliner.prefetch_next_layer(&dummy_layer1).unwrap();

        // Advance layer
        pipeliner.advance_layer().unwrap();
        assert_eq!(pipeliner.active_slot().unwrap().id, 2);
        assert_eq!(pipeliner.active_slot().unwrap().buffer[0], 0xAA);
    }

    #[test]
    fn test_expert_vram_cache_lru() {
        let backend = Arc::new(MockVramBackend::new());
        let budget = VramBudget::new(4096, 512);
        let mut cache = ExpertVramCache::new(backend.clone(), budget.clone(), 2, 256);

        let exp0 = vec![0x10; 256];
        let exp1 = vec![0x20; 256];
        let exp2 = vec![0x30; 256];

        cache.get_or_load(0, &exp0).unwrap();
        cache.get_or_load(1, &exp1).unwrap();
        assert_eq!(backend.active_count(), 2);
        assert_eq!(budget.current_vram_usage(), 512);

        // Load 3rd expert: must evict expert 0
        cache.get_or_load(2, &exp2).unwrap();
        assert_eq!(backend.active_count(), 2);
        assert_eq!(budget.current_vram_usage(), 512);
        assert!(!cache.slots.contains_key(&0));
        assert!(cache.slots.contains_key(&1));
        assert!(cache.slots.contains_key(&2));

        // Wrong size payload must fail without leaking budget
        assert!(cache.get_or_load(3, &[0u8; 10]).is_err());
        assert_eq!(budget.current_vram_usage(), 512);
    }
}
