"""Scoped selection of the installed safetensors storage backend.

Called only during single-worker initialization, before model task threads exist.
No fallback: a rejected or unavailable backend must fail preparation visibly.
"""
from contextlib import contextmanager
from functools import wraps
from pathlib import Path


def _device_weights(filename, backend, dtype):
    # Bound mapped CPU pages to one group plus the largest individual tensor.
    from safetensors import safe_open
    with safe_open(filename, framework="pt", device="cpu", backend=backend) as reader:
        names = iter(reader.keys())
    weights = {}
    while True:
        with safe_open(filename, framework="pt", device="cpu", backend=backend) as reader:
            size = 0
            for name in names:
                tensor = reader.get_tensor(name)
                size += tensor.numel() * tensor.element_size()
                weights[name] = tensor.to(device="cuda", dtype=dtype if tensor.is_floating_point() else tensor.dtype)
                del tensor
                if size >= 128 * 1024 * 1024:
                    break
            else:
                return weights


@contextmanager
def weight_loader(backend, module=None, *, lite_file=None, dtype=None):
    if backend not in ('mmap', 'pread'):
        raise ValueError('WEIGHT_LOADER_BACKEND')
    if module is None:
        import safetensors.torch as module
    original = module.load_file

    @wraps(original)
    def load(filename, device='cpu', **kwargs):
        if 'backend' in kwargs and kwargs['backend'] != backend:
            raise ValueError('WEIGHT_LOADER_CONFLICT')
        if lite_file is not None and Path(filename).resolve() == lite_file:
            if str(device) != "cpu" or dtype is None:
                raise ValueError("WEIGHT_DEVICE_CONFLICT")
            return _device_weights(filename, backend, dtype)
        kwargs['backend'] = backend
        return original(filename, device=device, **kwargs)

    module.load_file = load
    try:
        yield
    finally:
        module.load_file = original


@contextmanager
def lite_device_loader(pipeline_module, dtype):
    """Use Diffusers' per-tensor placement only for the Lite denoiser."""
    original = pipeline_module.WanModelAudioProject

    class DeviceLoader:
        @staticmethod
        def from_pretrained(directory):
            return original.from_pretrained(
                directory, torch_dtype=dtype, device_map={"": "cuda"},
                low_cpu_mem_usage=True, local_files_only=True,
            )

    pipeline_module.WanModelAudioProject = DeviceLoader
    try:
        yield
    finally:
        pipeline_module.WanModelAudioProject = original
