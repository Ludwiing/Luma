#!/usr/bin/env python3
"""Prueba de integración local del visor. Solo usa una carta de ajuste de FFmpeg."""
import argparse
import socket
import subprocess
import time

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--puerto", type=int, default=39391)
    args = parser.parse_args()
    jpeg = subprocess.check_output([
        "ffmpeg", "-v", "error", "-f", "lavfi", "-i", "testsrc=size=1280x720",
        "-frames:v", "1", "-c:v", "mjpeg", "-pix_fmt", "yuvj444p",
        "-q:v", "3", "-f", "image2pipe", "pipe:1"
    ])
    assert jpeg.startswith(b"\xff\xd8") and jpeg.endswith(b"\xff\xd9")
    packet = len(jpeg).to_bytes(4, "big") + jpeg
    with socket.create_connection(("127.0.0.1", args.puerto), timeout=4) as connection:
        hello = connection.makefile("rb", buffering=0).readline(96)
        pieces = hello.split()
        if (not hello.endswith(b"\n") or len(pieces) != 4 or pieces[0] != b"LUMA/1"
                or not all(0 < int(part) <= 16384 for part in pieces[1:])):
            raise ValueError(f"Saludo inesperado {hello!r}")
        print(hello.decode("ascii").strip())
        # Fragmenta el encabezado y agrupa el resto con otro paquete completo.
        connection.sendall(packet[:2])
        time.sleep(.01)
        connection.sendall(packet[2:] + packet)
        for sequence in range(120):
            if connection.recv(1) != b"\x01":
                raise RuntimeError(f"Falta el acuse del cuadro {sequence + 1}.")
            if sequence < 118:
                time.sleep(1 / 30)
                connection.sendall(packet)
    print("Se recibieron los 120 acuses. El visor debe volver al inicio.")

if __name__ == "__main__":
    main()
