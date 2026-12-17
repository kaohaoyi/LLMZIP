# Comprehensive LLMZIP End-to-End Sandbox Human QA & Novice UX Audit Script

$ErrorActionPreference = "Continue"
$binary = ".\target\release\llmzip.exe"
$sandboxDir = ".\.scratch\qa_sandbox"

if (Test-Path $sandboxDir) {
    Remove-Item -Recurse -Force $sandboxDir
}
New-Item -ItemType Directory -Path $sandboxDir | Out-Null

Write-Host "================================================================================" -ForegroundColor Cyan
Write-Host "      LLMZIP Exhaustive End-to-End Sandbox Human QA & Novice UX Audit           " -ForegroundColor Cyan
Write-Host "================================================================================" -ForegroundColor Cyan

$passed = 0
$failed = 0

function Assert-Test {
    param(
        [string]$Name,
        [scriptblock]$Action,
        [int]$ExpectedExitCode,
        [string]$ExpectedOutputSubstring
    )

    Write-Host -NoNewline "[TEST] $Name ... "
    $procOutput = & $Action 2>&1 | Out-String
    $actualExitCode = $LASTEXITCODE

    $codeMatch = ($actualExitCode -eq $ExpectedExitCode)
    $outputMatch = ($ExpectedOutputSubstring -eq "" -or ($procOutput -like "*$ExpectedOutputSubstring*"))

    if ($codeMatch -and $outputMatch) {
        Write-Host "PASSED" -ForegroundColor Green
        $script:passed++
    } else {
        Write-Host "FAILED" -ForegroundColor Red
        Write-Host "   Expected Exit Code: $ExpectedExitCode, Actual: $actualExitCode" -ForegroundColor Yellow
        Write-Host "   Expected Substring: '$ExpectedOutputSubstring'" -ForegroundColor Yellow
        Write-Host "   Output was:`n$procOutput" -ForegroundColor Gray
        $script:failed++
    }
}

# -----------------------------------------------------------------------------
# Part 1: CLI Ergonomics, Help Screens & Version Flags
# -----------------------------------------------------------------------------
Write-Host "`n--- Part 1: CLI Ergonomics & Help Screens ---" -ForegroundColor Yellow

Assert-Test -Name "Help Flag (--help)" -Action {
    & $binary --help
} -ExpectedExitCode 0 -ExpectedOutputSubstring "Zero-Temp-File Streaming LLM Quantizer"

Assert-Test -Name "Short Help Flag (-h)" -Action {
    & $binary -h
} -ExpectedExitCode 0 -ExpectedOutputSubstring "Commands:"

Assert-Test -Name "Version Flag (--version)" -Action {
    & $binary --version
} -ExpectedExitCode 0 -ExpectedOutputSubstring "v0.3.0"

Assert-Test -Name "Short Version Flag (-V)" -Action {
    & $binary -V
} -ExpectedExitCode 0 -ExpectedOutputSubstring "v0.3.0"

Assert-Test -Name "No Arguments (Exit 1 with Usage)" -Action {
    & $binary
} -ExpectedExitCode 1 -ExpectedOutputSubstring "Usage:"

Assert-Test -Name "Subcommand Help: inspect --help" -Action {
    & $binary inspect --help
} -ExpectedExitCode 0 -ExpectedOutputSubstring "Usage: llmzip inspect <shard.safetensors>"

Assert-Test -Name "Subcommand Help: quantize --help" -Action {
    & $binary quantize --help
} -ExpectedExitCode 0 -ExpectedOutputSubstring "Usage: llmzip quantize <input.safetensors> <output.gguf>"

Assert-Test -Name "Subcommand Help: verify --help" -Action {
    & $binary verify --help
} -ExpectedExitCode 0 -ExpectedOutputSubstring "Usage: llmzip verify <output.gguf>"

Assert-Test -Name "Subcommand Help: wal-info --help" -Action {
    & $binary wal-info --help
} -ExpectedExitCode 0 -ExpectedOutputSubstring "Usage: llmzip wal-info <output.gguf.wal>"

Assert-Test -Name "Unknown Command Handling" -Action {
    & $binary foo_bar
} -ExpectedExitCode 1 -ExpectedOutputSubstring "Error: Unknown command 'foo_bar'"

# -----------------------------------------------------------------------------
# Part 2: Novice User Experience & Input Validation Guardrails
# -----------------------------------------------------------------------------
Write-Host "`n--- Part 2: Novice UX & Error Scenarios ---" -ForegroundColor Yellow

Assert-Test -Name "Missing File for inspect" -Action {
    & $binary inspect "$sandboxDir\nonexistent.safetensors"
} -ExpectedExitCode 1 -ExpectedOutputSubstring "does not exist"

Assert-Test -Name "Missing Arguments for quantize" -Action {
    & $binary quantize "$sandboxDir\only_one_arg.safetensors"
} -ExpectedExitCode 1 -ExpectedOutputSubstring "requires both <input.safetensors> and <output.gguf>"

Assert-Test -Name "Missing Input File for quantize" -Action {
    & $binary quantize "$sandboxDir\nonexistent.safetensors" "$sandboxDir\out.gguf"
} -ExpectedExitCode 1 -ExpectedOutputSubstring "does not exist"

Assert-Test -Name "Invalid Preset for quantize" -Action {
    & $binary quantize "$sandboxDir\in.safetensors" "$sandboxDir\out.gguf" --preset "q4_0"
} -ExpectedExitCode 1 -ExpectedOutputSubstring "Unknown quantization preset 'q4_0'"

Assert-Test -Name "Unrecognized Option for quantize" -Action {
    & $binary quantize "$sandboxDir\in.safetensors" "$sandboxDir\out.gguf" --bogus-flag
} -ExpectedExitCode 1 -ExpectedOutputSubstring "Unrecognized option '--bogus-flag'"

# Test Truncated file (< 8 bytes)
$truncatedFile = "$sandboxDir\truncated.safetensors"
[System.IO.File]::WriteAllBytes($truncatedFile, [byte[]]@(1, 2, 3, 4))

Assert-Test -Name "Truncated File (< 8 bytes)" -Action {
    & $binary inspect $truncatedFile
} -ExpectedExitCode 1 -ExpectedOutputSubstring "smaller than 8 bytes"

# Test Forbidden Pickle File [E12]
$pickleFile = "$sandboxDir\model.bin"
[System.IO.File]::WriteAllBytes($pickleFile, [byte[]]@(0, 0, 0, 0, 0, 0, 0, 0))

Assert-Test -Name "Forbidden PyTorch .bin Pickle [E12]" -Action {
    & $binary inspect $pickleFile
} -ExpectedExitCode 1 -ExpectedOutputSubstring "E12 Security"

# -----------------------------------------------------------------------------
# Part 3: Synthetic SafeTensors Model Generator
# -----------------------------------------------------------------------------
Write-Host "`n--- Part 3: Generating Realistic Multi-Tensor SafeTensors Model ---" -ForegroundColor Yellow

$headerObj = @{
    "model.embed_tokens.weight" = @{
        dtype = "F16"
        shape = @(2, 256)
        data_offsets = @(0, 1024)
    }
    "model.layers.0.input_layernorm.weight" = @{
        dtype = "F32"
        shape = @(256)
        data_offsets = @(1024, 2048)
    }
    "model.layers.0.self_attn.q_proj.weight" = @{
        dtype = "F16"
        shape = @(256, 256)
        data_offsets = @(2048, 133120)
    }
    "model.layers.0.self_attn.k_proj.weight" = @{
        dtype = "F16"
        shape = @(256, 256)
        data_offsets = @(133120, 264192)
    }
    "model.layers.0.self_attn.v_proj.weight" = @{
        dtype = "F16"
        shape = @(256, 256)
        data_offsets = @(264192, 395264)
    }
    "model.layers.0.self_attn.o_proj.weight" = @{
        dtype = "F16"
        shape = @(256, 256)
        data_offsets = @(395264, 526336)
    }
    "model.layers.0.post_attention_layernorm.weight" = @{
        dtype = "F32"
        shape = @(256)
        data_offsets = @(526336, 527360)
    }
    "model.layers.0.mlp.gate_proj.weight" = @{
        dtype = "F16"
        shape = @(256, 256)
        data_offsets = @(527360, 658432)
    }
    "model.layers.0.mlp.up_proj.weight" = @{
        dtype = "F16"
        shape = @(256, 256)
        data_offsets = @(658432, 789504)
    }
    "model.layers.0.mlp.down_proj.weight" = @{
        dtype = "F16"
        shape = @(256, 256)
        data_offsets = @(789504, 920576)
    }
    "model.norm.weight" = @{
        dtype = "F32"
        shape = @(256)
        data_offsets = @(920576, 921600)
    }
    "lm_head.weight" = @{
        dtype = "F16"
        shape = @(2, 256)
        data_offsets = @(921600, 922624)
    }
}

$headerJson = $headerObj | ConvertTo-Json -Compress
$headerBytes = [System.Text.Encoding]::UTF8.GetBytes($headerJson)
$headerLen = [uint64]$headerBytes.Length
$headerLenBytes = [System.BitConverter]::GetBytes($headerLen)

$totalDataBytes = 922624
$syntheticFile = "$sandboxDir\llama_test_model.safetensors"

$stream = [System.IO.File]::Create($syntheticFile)
$stream.Write($headerLenBytes, 0, 8)
$stream.Write($headerBytes, 0, $headerBytes.Length)

# Fill data with deterministic pseudo-random FP16 values (e.g. 0.125f16 = 0x3000)
$chunk = New-Object byte[] 65536
for ($i = 0; $i -lt $chunk.Length; $i += 2) {
    $chunk[$i] = 0x00
    $chunk[$i + 1] = 0x38 # ~0.5 in FP16
}
$remaining = $totalDataBytes
while ($remaining -gt 0) {
    $toWrite = [System.Math]::Min($remaining, $chunk.Length)
    $stream.Write($chunk, 0, $toWrite)
    $remaining -= $toWrite
}
$stream.Close()

Write-Host "Created synthetic model shard: $syntheticFile (Total: $((Get-Item $syntheticFile).Length) bytes)" -ForegroundColor Green

# -----------------------------------------------------------------------------
# Part 4: Testing inspect on Real Synthetic Model
# -----------------------------------------------------------------------------
Write-Host "`n--- Part 4: Testing 'llmzip inspect' ---" -ForegroundColor Yellow

Assert-Test -Name "llmzip inspect synthetic model" -Action {
    & $binary inspect $syntheticFile
} -ExpectedExitCode 0 -ExpectedOutputSubstring "LLMZIP Preflight Inspection Report"

# -----------------------------------------------------------------------------
# Part 5: Testing quantize Across All 6 Presets
# -----------------------------------------------------------------------------
Write-Host "`n--- Part 5: Testing 'llmzip quantize' for All Presets ---" -ForegroundColor Yellow

$presets = @("q4_k_m", "q8_0", "awq", "nvfp4", "mxfp4", "fp8")

foreach ($p in $presets) {
    $outFile = "$sandboxDir\output_$p.gguf"
    Assert-Test -Name "quantize with preset '$p'" -Action {
        & $binary quantize $syntheticFile $outFile --preset $p --sanitize
    } -ExpectedExitCode 0 -ExpectedOutputSubstring "Successfully committed"

    Assert-Test -Name "verify output for preset '$p'" -Action {
        & $binary verify $outFile
    } -ExpectedExitCode 0 -ExpectedOutputSubstring "passed cryptographic commit verification"
}

# -----------------------------------------------------------------------------
# Part 6: Testing verify with Corrupted / Unverified / Poisoned Headers
# -----------------------------------------------------------------------------
Write-Host "`n--- Part 6: Testing 'llmzip verify' Failure Modes ---" -ForegroundColor Yellow

# 1. Unverified file (UNVF magic)
$unvfFile = "$sandboxDir\unverified.gguf"
[System.IO.File]::WriteAllBytes($unvfFile, [System.Text.Encoding]::ASCII.GetBytes("UNVF`0`0`0`0`0`0`0`0"))
Assert-Test -Name "verify UNVF unverified magic" -Action {
    & $binary verify $unvfFile
} -ExpectedExitCode 1 -ExpectedOutputSubstring "UNVERIFIED"

# 2. Poisoned file (POIS magic)
$poisFile = "$sandboxDir\poisoned.gguf"
[System.IO.File]::WriteAllBytes($poisFile, [System.Text.Encoding]::ASCII.GetBytes("POISONED"))
Assert-Test -Name "verify POIS quarantined magic" -Action {
    & $binary verify $poisFile
} -ExpectedExitCode 1 -ExpectedOutputSubstring "QUARANTINED"

# 3. Invalid magic
$invalidFile = "$sandboxDir\corrupt.gguf"
[System.IO.File]::WriteAllBytes($invalidFile, [System.Text.Encoding]::ASCII.GetBytes("RANDOM_BYTES"))
Assert-Test -Name "verify invalid header magic" -Action {
    & $binary verify $invalidFile
} -ExpectedExitCode 1 -ExpectedOutputSubstring "INVALID HEADER"

# -----------------------------------------------------------------------------
# Part 7: Testing Micro-WAL Info & Progress Display
# -----------------------------------------------------------------------------
Write-Host "`n--- Part 7: Testing 'llmzip wal-info' ---" -ForegroundColor Yellow

# Generate a real valid Micro-WAL using rust via inline command or pre-saved binary
# Magic: LZIPWAL1 (8 bytes)
$walFile = "$sandboxDir\test_wal.wal"
$walBytes = New-Object byte[] 152
# "LZIPWAL1" = 0x4C, 0x5A, 0x49, 0x50, 0x57, 0x41, 0x4C, 0x31
$walBytes[0] = 0x4C; $walBytes[1] = 0x5A; $walBytes[2] = 0x49; $walBytes[3] = 0x50
$walBytes[4] = 0x57; $walBytes[5] = 0x41; $walBytes[6] = 0x4C; $walBytes[7] = 0x31
# Version = 1
$walBytes[8] = 1; $walBytes[9] = 0; $walBytes[10] = 0; $walBytes[11] = 0
# ShardIdx = 0
$walBytes[12] = 0; $walBytes[13] = 0; $walBytes[14] = 0; $walBytes[15] = 0
# Confirmed Offset = 524288 (0x00080000)
$walBytes[16] = 0; $walBytes[17] = 0; $walBytes[18] = 8; $walBytes[19] = 0; $walBytes[20] = 0; $walBytes[21] = 0; $walBytes[22] = 0; $walBytes[23] = 0
# MidState: 24..136 (tail_len = 0 at byte 56..64)
# Total Tensors = 12 at 136..140
$walBytes[136] = 12; $walBytes[137] = 0; $walBytes[138] = 0; $walBytes[139] = 0
# Bitset: 8 completed tensors out of 12 (0x00FF) at 144..152
$walBytes[144] = 0xFF; $walBytes[145] = 0x00

# Compute CRC32 using 64-bit integers in PowerShell
$crcTable = New-Object int64[] 256
$poly = [int64]0xEDB88320L
for ($i = 0; $i -lt 256; $i++) {
    $c = [int64]$i
    for ($k = 0; $k -lt 8; $k++) {
        if (($c -band 1L) -ne 0L) {
            $c = ($c -shr 1) -bxor $poly
        } else {
            $c = $c -shr 1
        }
    }
    $crcTable[$i] = $c
}

$crc = [int64]0xFFFFFFFFL
# Compute over 0..140 and 144..152
for ($i = 0; $i -lt 140; $i++) {
    $b = [int64]$walBytes[$i]
    $idx = [int](($crc -bxor $b) -band 0xFFL)
    $crc = ($crc -shr 8) -bxor $crcTable[$idx]
}
for ($i = 144; $i -lt 152; $i++) {
    $b = [int64]$walBytes[$i]
    $idx = [int](($crc -bxor $b) -band 0xFFL)
    $crc = ($crc -shr 8) -bxor $crcTable[$idx]
}
$finalCrc = ($crc -bxor 0xFFFFFFFFL) -band 0xFFFFFFFFL

$crcBytes = [System.BitConverter]::GetBytes([uint32]$finalCrc)
[System.Array]::Copy($crcBytes, 0, $walBytes, 140, 4)

[System.IO.File]::WriteAllBytes($walFile, $walBytes)

Assert-Test -Name "wal-info on valid Micro-WAL" -Action {
    & $binary wal-info $walFile
} -ExpectedExitCode 0 -ExpectedOutputSubstring "LLMZIP Micro-WAL Journal Status"

# Corrupt WAL file CRC32
$corruptWalFile = "$sandboxDir\corrupt_wal.wal"
$corruptBytes = [byte[]]$walBytes.Clone()
$corruptBytes[140] = [byte]($corruptBytes[140] -bxor 0xFF) # Flip CRC byte
[System.IO.File]::WriteAllBytes($corruptWalFile, $corruptBytes)

Assert-Test -Name "wal-info on CRC32-corrupted Micro-WAL" -Action {
    & $binary wal-info $corruptWalFile
} -ExpectedExitCode 1 -ExpectedOutputSubstring "CRC32 mismatch"

# -----------------------------------------------------------------------------
# Summary
# -----------------------------------------------------------------------------
Write-Host "`n================================================================================" -ForegroundColor Cyan
Write-Host "                LLMZIP QA & Novice UX Audit Summary                             " -ForegroundColor Cyan
Write-Host "================================================================================" -ForegroundColor Cyan
Write-Host "Total Tests: $($passed + $failed)"
Write-Host "Passed:      $passed" -ForegroundColor Green
Write-Host "Failed:      $failed" -ForegroundColor $(if ($failed -eq 0) { "Green" } else { "Red" })

if ($failed -gt 0) {
    exit 1
} else {
    exit 0
}
