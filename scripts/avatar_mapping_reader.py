"""Copy slot bytes out of the worker's named shared-memory pool.

The engine owns this protocol: argv is ``(name, pool_bytes)`` and every request
is a pair of little-endian u32 ``(offset, size)`` on stdin; the requested slice
is written to stdout and flushed. Anything outside the declared pool is refused
so a corrupt metadata packet can never read memory it did not announce.
"""
import sys
from multiprocessing import shared_memory


def fail(code, reason):
    print(f'AVATAR_MAPPING_READER {reason}', file=sys.stderr, flush=True)
    return code


def main():
    if len(sys.argv) != 3:
        return fail(2, f'argv {sys.argv[1:]}')
    name = sys.argv[1]
    try:
        pool = int(sys.argv[2])
    except ValueError:
        return fail(2, f'pool {sys.argv[2]!r}')
    if not name or pool <= 0:
        return fail(2, f'name {name!r} pool {pool}')
    memory = shared_memory.SharedMemory(name=name)
    try:
        if len(memory.buf) != pool:
            return fail(3, f'size {len(memory.buf)} != {pool}')
        source, sink = sys.stdin.buffer, sys.stdout.buffer
        while True:
            header = source.read(16)
            if len(header) != 16:
                if header:
                    fail(5, f'header {header!r}')
                return 0
            offset = int.from_bytes(header[:8], 'little')
            size = int.from_bytes(header[8:], 'little')
            if size == 0 or offset + size > pool:
                return fail(4, f'request {offset}+{size} > {pool}')
            sink.write(bytes(memory.buf[offset:offset + size]))
            sink.flush()
    finally:
        memory.close()


if __name__ == '__main__':
    sys.exit(main())
