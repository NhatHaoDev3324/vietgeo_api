import argparse
import socket
import ssl
import time


def main():
    parser = argparse.ArgumentParser(description="Probe one staging ingress connection; never run on production.")
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument("--ca", required=True)
    parser.add_argument("--case", choices=("header", "body", "receive"), required=True)
    parser.add_argument("--timeout", type=float, required=True)
    args = parser.parse_args()
    if not 1 <= args.port <= 65535 or not 0 < args.timeout <= 30:
        parser.error("port or timeout out of range")
    context = ssl.create_default_context(cafile=args.ca)
    raw = socket.create_connection(("127.0.0.1", args.port), timeout=5)
    if args.case == "receive":
        raw.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 1024)
    with context.wrap_socket(raw, server_hostname="localhost") as conn:
        conn.settimeout(args.timeout + 3)
        started = time.monotonic()
        if args.case == "header":
            conn.sendall(b"GET /health HTTP/1.1\r\nHost: localhost\r\nX-Probe: ")
        elif args.case == "body":
            conn.sendall(b"GET /health HTTP/1.1\r\nHost: localhost\r\nContent-Length: 4\r\nConnection: close\r\n\r\na")
        else:
            conn.sendall(b"GET /large HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            head = conn.recv(1024)
            if not head.startswith(b"HTTP/1.1 200 "):
                raise AssertionError(repr(head[:100]))
            time.sleep(args.timeout + 2)
            print(f"receive: stopped reading for {time.monotonic() - started:.3f}s; verify the ingress access log byte count and duration")
            return
        response = conn.recv(1024)
        elapsed = time.monotonic() - started
        if response and not response.startswith(b"HTTP/1.1 408 "):
            raise AssertionError(repr(response[:100]))
        if not args.timeout * 0.7 <= elapsed <= args.timeout + 3:
            raise AssertionError(f"unexpected timeout {elapsed:.3f}s")
        print(f"{args.case}: ingress closed or returned 408 after {elapsed:.3f}s")


if __name__ == "__main__":
    main()
