#!/usr/bin/env -S python3 -B
"""An HTTPS CONNECT proxy that tunnels only to the hosts in allowlist, one `host:port` per line.

It is the replay network's one way out: a replay reaches it on its internal network, where it alone also sits on the
bridge. Every request is logged to stdout as `allow <host:port>` or `deny <target>`.
"""

import asyncio
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
PORT = int(os.environ.get("PROXY_PORT", "3128"))


def allowlist():
    with open(os.path.join(HERE, "allowlist"), encoding="utf-8") as handle:
        return {line.strip() for line in handle if line.strip() and not line.startswith("#")}


async def pipe(reader, writer):
    try:
        while data := await reader.read(65536):
            writer.write(data)
            await writer.drain()
    except (ConnectionError, asyncio.CancelledError):
        pass
    finally:
        writer.close()


async def handle(reader, writer, allowed):
    try:
        request = await asyncio.wait_for(reader.readuntil(b"\r\n\r\n"), timeout=30)
    except (asyncio.IncompleteReadError, asyncio.LimitOverrunError, asyncio.TimeoutError):
        writer.close()
        return
    first = request.split(b"\r\n", 1)[0].decode("latin-1").split()
    target = first[1] if len(first) == 3 else "?"
    if len(first) != 3 or first[0] != "CONNECT" or target not in allowed:
        print(f"deny {target}", flush=True)
        writer.write(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
        await writer.drain()
        writer.close()
        return
    host, _, port = target.rpartition(":")
    try:
        up_reader, up_writer = await asyncio.wait_for(asyncio.open_connection(host, int(port)), timeout=30)
    except (OSError, asyncio.TimeoutError):
        print(f"fail {target}", flush=True)
        writer.write(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n")
        await writer.drain()
        writer.close()
        return
    print(f"allow {target}", flush=True)
    writer.write(b"HTTP/1.1 200 Connection Established\r\n\r\n")
    await writer.drain()
    await asyncio.gather(pipe(reader, up_writer), pipe(up_reader, writer))


async def main():
    allowed = allowlist()
    server = await asyncio.start_server(lambda r, w: handle(r, w, allowed), "0.0.0.0", PORT)
    print(f"listening on {PORT}, allowing {sorted(allowed)}", flush=True)
    async with server:
        await server.serve_forever()


if __name__ == "__main__":
    try:
        asyncio.run(main())
    except KeyboardInterrupt:
        sys.exit(0)
