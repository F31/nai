import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'scripts'))
from avatar_weight_loader import lite_device_loader, weight_loader


class LoaderTests(unittest.TestCase):
    def test_device_batches_release_mapping_and_preserve_integer_dtype(self):
        from contextlib import contextmanager
        from unittest.mock import patch
        from avatar_weight_loader import _device_weights
        batches = []

        @contextmanager
        def opened(filename, **kwargs):
            batch = []
            batches.append(batch)

            def tensor(name):
                batch.append(name)
                return SimpleNamespace(
                    numel=lambda: 32 * 1024 * 1024, element_size=lambda: 4,
                    is_floating_point=lambda: name == "weight", dtype="int32",
                    to=lambda device, dtype: (device, dtype))

            yield SimpleNamespace(keys=lambda: ["weight", "index"], get_tensor=tensor)

        with patch.dict(sys.modules, safetensors=SimpleNamespace(safe_open=opened)):
            result = _device_weights("lite", "mmap", "bf16")
        self.assertEqual([b for b in batches if b], [["weight"], ["index"]])
        self.assertEqual(result, {"weight": ("cuda", "bf16"), "index": ("cuda", "int32")})

    def test_lite_device_scope_restores_on_success_and_failure(self):
        for fail in (False, True):
            calls = []
            def load(path, **kwargs):
                calls.append((path, kwargs))
                if fail:
                    raise OSError("load failed")
                return 42
            original = SimpleNamespace(from_pretrained=load)
            module = SimpleNamespace(WanModelAudioProject=original)
            def run():
                with lite_device_loader(module, "bf16"):
                    return module.WanModelAudioProject.from_pretrained("lite")
            if fail:
                with self.assertRaises(OSError):
                    run()
            else:
                self.assertEqual(run(), 42)
            self.assertIs(module.WanModelAudioProject, original)
            self.assertEqual(calls, [("lite", dict(torch_dtype="bf16", device_map={"": "cuda"},
                                                  low_cpu_mem_usage=True, local_files_only=True))])

    def test_selection_preserves_device_and_restores(self):
        calls = []
        def load(path, **kwargs):
            calls.append((path, kwargs))
            return {'tensor': 1}
        module = SimpleNamespace(load_file=load)
        with weight_loader('pread', module):
            self.assertEqual(module.load_file('weights', device='cpu'), {'tensor': 1})
        self.assertIs(module.load_file, load)
        self.assertEqual(calls, [('weights', {'device': 'cpu', 'backend': 'pread'})])

    def test_exception_restores_without_fallback(self):
        def load(*args, **kwargs):
            raise OSError('failed')
        module = SimpleNamespace(load_file=load)
        with self.assertRaises(OSError):
            with weight_loader('pread', module):
                module.load_file('weights')
        self.assertIs(module.load_file, load)

    def test_unknown_and_conflicting_backend_rejected(self):
        module = SimpleNamespace(load_file=lambda *a, **k: None)
        with self.assertRaises(ValueError):
            with weight_loader('unknown', module):
                pass
        with weight_loader('pread', module):
            with self.assertRaises(ValueError):
                module.load_file('weights', backend='mmap')


if __name__ == '__main__':
    unittest.main()
