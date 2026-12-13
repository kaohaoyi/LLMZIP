# LLMZIP 社群需求反饋與今後更新規劃 (Community Roadmap)

本文件由 `marketing/comment_watcher.py` 自動記錄社群反饋、好感度走勢，並彙整出版本迭代需求。

---

## 一、 好感度監控與分級應對機制

| 級別 | 好感度分類 | 典型社群表現 | 應對方針 |
| :---: | :--- | :--- | :--- |
| **Tier 1 (9~10分)** | **鐵粉 / 積極採用者** | 主動留 Star、讚賞架構乾淨、回報實測省下容量 | 邀請提供更多硬體 Benchmark 跑分，建立社群信譽。 |
| **Tier 2 (7~8分)** | **高潛力用戶 / 功能需求** | 詢問特定格式（S3、Python binding、GPU 直接解壓） | 表明已在 Roadmap 排程中，直接記錄至更新清單。 |
| **Tier 3 (5~6分)** | **中立技術討論** | 探討分塊大小 (Chunk Size)、演算法哈希碰撞率 | 以底層架構代碼（`crates/llmzip-core/`）深入切磋。 |
| **Tier 4 (1~4分)** | **質疑 / 挑戰者** | 「這用 Hardlink 就好」、「又在重複造輪子」 | 絕不情緒化，直接拿出不可替代性論據（跨 mount 點、不同量化權重去重）。 |

---

## 二、 社群觸發之今後版本更新儲備庫 (Future Updates Backlog)

當社群出現特定功能呼聲時，系統自動標記並排入後續更新：

- [ ] **v0.1.1 (開發者生態快速更新)**
  - [ ] **PyPI Wheel (`llmzip-py`)**：透過 PyO3 包裝，讓 Python 使用者可直接 `pip install llmzip` 呼叫。
  - [ ] **Docker 官方映像檔**：預裝 LLMZIP 與 llama.cpp 的開箱即用容器。
- [ ] **v0.2.0 (雲端與大型基礎設施支援)**
  - [ ] **遠端 S3 / HTTP Range 虛擬掛載**：免全量下載權重，直接虛擬 mmap 讀取遠端 GGUF。
  - [ ] **二向 Safetensors 雙向轉出**：支援將 `.llmzip` 檔案逆向導回標準 `.safetensors`。
- [ ] **v0.3.0 (高階硬體加速研究)**
  - [ ] **GPU Direct Storage (GDS) 探索**：評估 NVMe 直接解壓至 GPU VRAM 之可行性。

---

## 三、 即時反饋紀錄檔

所有社群即時留言的好感度評分與更新需求將自動結構化沉澱於：
`marketing/community_feedback.jsonl`
