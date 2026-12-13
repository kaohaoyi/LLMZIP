import json
import os
import struct
import tempfile
import unittest


def create_synthetic_safetensors(path: str):
    # Create simple tensor
    tensor_data = bytes([0x12] * 512)
    header = {
        "model.embed_tokens.weight": {
            "dtype": "F32",
            "shape": [128, 1],
            "data_offsets": [0, 512],
        },
        "__metadata__": {"format": "pt"},
    }
    header_json = json.dumps(header).encode("utf-8")
    header_len = len(header_json)

    with open(path, "wb") as f:
        f.write(struct.pack("<Q", header_len))
        f.write(header_json)
        f.write(tensor_data)


class TestLlmZipPy(unittest.TestCase):
    def _import_llmzip(self):
        try:
            import llmzip
            return llmzip
        except ImportError:
            if os.environ.get("LLMZIP_REQUIRE_PY_MODULE") == "1":
                self.fail("llmzip module must be installed when LLMZIP_REQUIRE_PY_MODULE=1")
            self.skipTest("llmzip module not compiled into Python site-packages")

    def test_version_and_imports(self):
        llmzip = self._import_llmzip()

        self.assertEqual(llmzip.version(), "0.3.0")
        self.assertTrue(hasattr(llmzip, "pull"))
        self.assertTrue(hasattr(llmzip, "swarm_seed"))
        self.assertTrue(hasattr(llmzip, "swarm_pull"))
        with self.assertRaises(ValueError):
            llmzip.swarm_seed("test-model", b"abcd", 0)

    def test_inspect_and_quantize_with_progress(self):
        llmzip = self._import_llmzip()

        with tempfile.TemporaryDirectory() as tmpdir:
            input_file = os.path.join(tmpdir, "model.safetensors")
            output_file = os.path.join(tmpdir, "model-q4km.gguf")
            create_synthetic_safetensors(input_file)

            # Test inspect
            info = llmzip.inspect(input_file)
            self.assertIn("total_file_size", info)
            self.assertIn("predicted_sizes", info)
            self.assertGreaterEqual(info["tensor_count"], 1)

            # Test quantize_stream with callback
            events = []

            def callback(event: llmzip.ProgressEvent):
                events.append(event)

            res = llmzip.quantize_stream(
                input_file,
                output_file,
                preset="q4_k_m",
                progress_callback=callback,
            )
            self.assertIn("committed_tensors", res)
            self.assertTrue(os.path.exists(output_file))
            self.assertGreater(len(events), 0)


if __name__ == "__main__":
    unittest.main()
