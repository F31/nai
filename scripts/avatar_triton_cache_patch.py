"""Guard triton's per-file cache against concurrent temp-dir removal.

triton 3.3.1 ``FileCacheManager.put`` ends with ``os.removedirs(temp_dir)``:
``removedirs`` recurses upward, so once ``temp_dir`` is gone it also deletes
the (possibly empty) hash directory above it. With torch.compile compiling
kernels on several threads inside the same hash directory, thread A's cleanup
can delete thread B's ``tmp.pid_*`` dir between ``makedirs`` and ``open``,
surfacing as ``FileNotFoundError`` inside ``put`` and failing the whole
compilation (observed as MODEL_PREPARATION_FAILED during CUDA warmup).

The patched body below mirrors triton 3.3.1 verbatim except that cleanup
removes only our own temp dir with ``shutil.rmtree``, never the parents.
"""
import functools
import json
import os
import shutil
import uuid


def install():
    from triton.runtime.cache import FileCacheManager

    if getattr(FileCacheManager.put, "_nai_concurrent_safe", False):
        return
    original = FileCacheManager.put

    @functools.wraps(original)
    def put(self, data, filename, binary=True):
        if not self.cache_dir:
            raise RuntimeError("Could not create or locate cache dir")
        binary = isinstance(data, bytes)
        if not binary:
            data = str(data)
        assert self.lock_path is not None
        filepath = self._make_path(filename)
        rnd_id = str(uuid.uuid4())
        pid = os.getpid()
        temp_dir = os.path.join(self.cache_dir, f"tmp.pid_{pid}_{rnd_id}")
        os.makedirs(temp_dir, exist_ok=True)
        temp_path = os.path.join(temp_dir, filename)
        mode = "wb" if binary else "w"
        with open(temp_path, mode) as f:
            f.write(data)
        try:
            os.replace(temp_path, filepath)
        except PermissionError:
            # Ignore PermissionError on Windows because it happens when
            # another process already put a file into the cache and locked
            # it by opening it.
            if os.name == "nt":
                os.remove(temp_path)
            else:
                raise
        # Non-recursive: parents may hold other threads' temp dirs.
        shutil.rmtree(temp_dir, ignore_errors=True)
        return filepath

    put._nai_concurrent_safe = True
    FileCacheManager.put = put
