#!/usr/bin/env python3
"""Visor local de Luma para a-Shell mini. Ejecuta python3 ~/Documents/luma.py."""
import base64
import hashlib
import os
import re
import secrets
import select
import socket
import struct
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

LOCAL = "127.0.0.1"
USB_PORT = 39391
MAX_FRAME = 32 * 1024 * 1024

PAGE = r"""<!doctype html>
<html lang="es">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,viewport-fit=cover">
<meta name="theme-color" content="#101114">
<title>Luma · USB-C</title>
<style>
*{box-sizing:border-box}html,body{margin:0;height:100%;overflow:hidden;background:#000;color:#f7f8fa;
font-family:-apple-system,BlinkMacSystemFont,system-ui,sans-serif;-webkit-user-select:none;touch-action:manipulation}
canvas{position:absolute;inset:0;width:100%;height:100%;object-fit:contain}
main{position:relative;display:grid;place-content:center;justify-items:center;text-align:center;padding:24px;
height:100%;background:radial-gradient(ellipse at 50% 15%,#222a22,#101114 72%)}
header{display:flex;align-items:center;gap:10px;margin-bottom:32px;font-size:24px;font-weight:700;letter-spacing:-1px}
svg{display:block}h1{font-size:clamp(25px,4vw,41px);letter-spacing:-1.5px;margin:15px 0 9px;line-height:1.1}
p{font-size:clamp(15px,1.9vw,18px);line-height:1.48;color:#b7bbc4;max-width:440px;margin:0}
small,nav{display:flex;gap:9px;align-items:center;justify-content:center}
small{font-weight:600;color:#c4f86a;letter-spacing:1px;font-size:13px}
i{background:currentColor;width:7px;height:7px;border-radius:50%;color:#c4f86a;box-shadow:0 0 15px #c4f86a66}
nav{position:absolute;left:50%;bottom:max(18px,env(safe-area-inset-bottom));transform:translateX(-50%);
font-size:14px;white-space:nowrap}nav.live{border-radius:32px;background:#17191df5;border:1px solid #ffffff24;
box-shadow:0 10px 36px #0006;padding:6px 7px 6px 16px}
button{appearance:none;font:inherit;font-weight:600;border:0;border-radius:30px;padding:12px 18px;
background:#2b2e34;color:#f3f5fa}button:active{opacity:.72}#full{background:#c4f86a;color:#141910}
#rate{font-variant-numeric:tabular-nums;color:#d6d7df}#rotate{display:none;margin-top:16px;color:#c4f86a;font-size:14px}
@media(orientation:portrait){#rotate{display:block}}
@media(max-height:440px){header{display:none}main{padding-bottom:65px}}
[hidden]{display:none!important}body.quiet{cursor:none}body.quiet nav{display:none}
</style>
<body>
<canvas aria-label="Pantalla del ordenador"></canvas>
<main>
<header>
<svg viewBox="0 0 1024 1024" width="41" height="41"><rect width="1024" height="1024" rx="245" fill="#c4f86a"/><rect x="132" y="196" width="568" height="398" rx="82" fill="#121611"/><rect x="274" y="380" width="668" height="498" rx="132" fill="#c4f86a"/><rect x="324" y="430" width="568" height="398" rx="82" fill="#121611"/><rect x="396" y="502" width="424" height="254" rx="20" fill="#c4f86a"/></svg>
Luma</header>
<small><i></i> USB-C</small>
<h1>Preparando el visor</h1><p>Midiendo la frecuencia de la pantalla…</p>
<div id="rotate">Gira el iPad para ver la pantalla en horizontal.</div>
</main>
<nav>
<i hidden></i><span id="rate" hidden></span>
<button id="full" hidden>Pantalla completa</button>
<button id="end" hidden>Desconectar</button>
<button id="quit">Cerrar visor</button>
</nav>
<script>
'use strict';
const $=s=>document.querySelector(s), canvas=$('canvas'), ctx=canvas.getContext('2d',{alpha:false,colorSpace:'srgb'});
const panel=$('main'),bar=$('nav'), full=$('#full'), root=document.documentElement;
let socket,closing=false,session='',timer,wake,frames=0,since=0,chain=Promise.resolve();
function controls(){
 clearTimeout(timer); document.body.classList.remove('quiet');
 if(panel.hidden)timer=setTimeout(()=>document.body.classList.add('quiet'),2600);
}
function message(title,detail){
 session=''; panel.hidden=false; bar.classList.remove('live'); controls();
 $('h1').textContent=title; $('p').textContent=detail;
 $('#end').hidden=$('#rate').hidden=$('nav i').hidden=true;
 $('#quit').hidden=false; ctx.clearRect(0,0,canvas.width,canvas.height);
}
async function awake(){
 if(!closing&&!document.hidden&&navigator.wakeLock&&(!wake||wake.released)){
  try{wake=await navigator.wakeLock.request('screen')}catch{}
 }
}
function send(s){if(socket&&socket.readyState===WebSocket.OPEN)socket.send(s)}
function disconnect(){send('stop');message('Desconectado','Pulsa Conectar en el ordenador para volver a usar el iPad.')}
$('#end').onclick=disconnect;
$('#quit').onclick=()=>{
 closing=true;send('quit');socket?.close();wake?.release();
 message('Visor cerrado','Vuelve a la terminal de a-Shell para iniciar otra sesión.');
 bar.hidden=true;$('#rotate').hidden=true;
};
full.hidden=!root.requestFullscreen&&!root.webkitRequestFullscreen;
full.onclick=async()=>{
 try{
  if(document.fullscreenElement||document.webkitFullscreenElement)
   await (document.exitFullscreen||document.webkitExitFullscreen).call(document);
  else await (root.requestFullscreen||root.webkitRequestFullscreen).call(root);
  awake();
 }catch{full.hidden=true}
};
for(const ev of ['fullscreenchange','webkitfullscreenchange'])
 document.addEventListener(ev,()=>full.textContent=document.fullscreenElement||document.webkitFullscreenElement?'Reducir':'Pantalla completa');
document.addEventListener('pointerdown',controls);
document.addEventListener('visibilitychange',awake);
window.addEventListener('pagehide',()=>{closing=true;socket?.close();wake?.release()});
const tick=()=>new Promise(resolve=>requestAnimationFrame(resolve));
async function measure(){
 const samples=[];let start=await tick();
 for(let i=0;i<10;i++){const t=await tick();samples.push(t-start);start=t}
 const hz=1000/(samples.sort((a,b)=>a-b)[5]||16.667);
 return Math.min(120,Math.max(24,Math.round(hz)));
}
async function draw(data,id){
 if(!id||id!==session)return;
 const jpg=data.slice(0,data.size,'image/jpeg');
 let frame,url;
 try{
  if(window.createImageBitmap){try{frame=await createImageBitmap(jpg)}catch{}}
  if(!frame){frame=new Image();url=URL.createObjectURL(jpg);frame.src=url;await frame.decode()}
  const now=await tick();if(id!==session)return;
  if(canvas.width!==frame.width||canvas.height!==frame.height){canvas.width=frame.width;canvas.height=frame.height}
  ctx.drawImage(frame,0,0);
  if(!panel.hidden){
   panel.hidden=true;$('#quit').hidden=true;bar.classList.add('live');
   $('#end').hidden=$('#rate').hidden=$('nav i').hidden=false;
   $('#rate').textContent='Luma';since=now;frames=0;controls();awake();
  }
  frames++;
  if(now-since>=1000){$('#rate').textContent=Math.round(1000*frames/(now-since))+' fps';frames=0;since=now}
  send('ack '+id);
 }catch{send('stop');message('Error de imagen','Prueba otra vez con una resolución inferior.')}
 finally{frame?.close?.();if(url)URL.revokeObjectURL(url)}
}
async function start(){
 const hz=await Promise.race([measure(),new Promise(r=>setTimeout(()=>r(60),650))]);
 const dpr=window.devicePixelRatio||1;
 const size=[screen.width||innerWidth,screen.height||innerHeight].sort((a,b)=>b-a).map(x=>Math.round(x*dpr));
 socket=new WebSocket('ws://'+location.host+location.pathname+'visor');
 socket.binaryType='blob';
 socket.onopen=()=>{send(size.join(' ')+' '+hz);awake()};
 socket.onmessage=({data})=>{
  if(typeof data==='string'){
   if(data==='ready')message('Listo para conectar','Selecciona este iPad en Luma y pulsa Conectar en el ordenador.');
   else if(data.startsWith('start ')){
    message('Preparando la pantalla','La conexión USB está lista. Esperando la primera imagen…');
    session=data.slice(6);
   }
   return;
  }
  const id=session;chain=chain.then(()=>draw(data,id));
 };
 socket.onclose=()=>{if(!closing){message('Visor sin conexión','Comprobando el servidor local de a-Shell…');setTimeout(start,1400)}};
}
start();
</script></body></html>"""


def read_exact(sock, size):
    """Luma puede repartir una cabecera o una imagen entre varias lecturas TCP."""
    data = bytearray(size)
    view = memoryview(data)
    while view:
        n = sock.recv_into(view)
        if not n:
            raise EOFError
        view = view[n:]
    return data


def send_ws(sock, data, opcode=1):
    if isinstance(data, str):
        data = data.encode("ascii")
    n = len(data)
    if n < 126:
        header = bytes((128 | opcode, n))
    elif n < 65536:
        header = struct.pack("!BBH", 128 | opcode, 126, n)
    else:
        header = struct.pack("!BBQ", 128 | opcode, 127, n)
    sock.sendall(header)
    sock.sendall(data)


def read_ws(sock):
    """El visor solo envía mensajes de control pequeños, completos y enmascarados."""
    while True:
        first, size = read_exact(sock, 2)
        if not 128 <= size <= 253:
            raise ValueError
        mask = read_exact(sock, 4)
        data = read_exact(sock, size & 127)
        plain = bytes(b ^ mask[i % 4] for i, b in enumerate(data))
        if first == 0x81:
            return plain.decode("ascii")
        if first == 0x88:
            send_ws(sock, b"", 8)
            raise EOFError
        if first == 0x89:
            send_ws(sock, plain, 10)
        elif first != 0x8A:
            raise ValueError


def bridge(ws, server):
    hello = read_ws(ws)
    if not re.fullmatch(r"[0-9]{3,5} [0-9]{3,5} [0-9]{1,3}", hello):
        return
    w, h, hz = map(int, hello.split())
    if not (128 <= h <= w <= 16384 and w <= 8*h and 1 <= hz <= 120):
        return
    greeting = f"LUMA/1 {w} {h} {hz}\n".encode("ascii")
    generation = 0
    send_ws(ws, "ready")
    while not server.done.is_set():
        ready = select.select([ws, server.usb], [], [], 0.5)[0]
        if ws in ready:
            if read_ws(ws) == "quit":
                server.done.set()
                return
        if server.usb not in ready:
            continue
        usb, _ = server.usb.accept()
        generation += 1
        with usb:
            usb.settimeout(5)
            usb.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            pending = 0
            try:
                usb.sendall(greeting)
                send_ws(ws, f"start {generation}")
                while not server.done.is_set():
                    ready = select.select([usb, ws, server.usb], [], [], 0.5)[0]
                    if server.usb in ready:
                        # Una segunda conexión no puede reemplazar una pantalla activa.
                        server.usb.accept()[0].close()
                    if ws in ready:
                        cmd = read_ws(ws)
                        if cmd == "quit":
                            server.done.set()
                            return
                        if cmd == "stop":
                            break
                        if cmd == f"ack {generation}" and pending:
                            usb.sendall(b"\x01")
                            pending -= 1
                    if usb in ready:
                        n, = struct.unpack("!I", read_exact(usb, 4))
                        if pending >= 2 or not 4 <= n <= MAX_FRAME:
                            break
                        jpeg = read_exact(usb, n)
                        if not jpeg.startswith(b"\xff\xd8") or not jpeg.endswith(b"\xff\xd9"):
                            break
                        send_ws(ws, jpeg, 2)
                        pending += 1
            except (EOFError, OSError):
                pass
        send_ws(ws, "ready")


class Viewer(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    rbufsize = 0
    disable_nagle_algorithm = True

    def log_message(self, *_):
        pass  # La URL local incluye un secreto temporal.

    def setup(self):
        super().setup()
        self.connection.settimeout(5)

    def do_GET(self):
        self.close_connection = True
        host = self.server.address
        if self.headers.get("Host") != host:
            return self.send_error(403)
        if self.path == self.server.path:
            body = PAGE.encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.send_header("Referrer-Policy", "no-referrer")
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("Connection", "close")
            self.send_header("Content-Security-Policy",
                             f"default-src 'none'; connect-src ws://{host}; img-src blob:; "
                             "script-src 'unsafe-inline'; style-src 'unsafe-inline'; frame-ancestors 'none'")
            self.end_headers()
            self.wfile.write(body)
            return
        if self.path != self.server.path + "visor":
            return self.send_error(404)
        key = self.headers.get("Sec-WebSocket-Key", "")
        if (self.headers.get("Origin") != "http://" + host
                or self.headers.get("Upgrade", "").lower() != "websocket"
                or self.headers.get("Sec-WebSocket-Version") != "13"
                or not re.fullmatch(r"[A-Za-z0-9+/]{22}==", key)):
            return self.send_error(403)
        if not self.server.active.acquire(False):
            return self.send_error(409)
        try:
            accept = hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode("ascii"))
            self.send_response_only(101, "Switching Protocols")
            self.send_header("Upgrade", "websocket")
            self.send_header("Connection", "Upgrade")
            self.send_header("Sec-WebSocket-Accept", base64.b64encode(accept.digest()).decode("ascii"))
            self.end_headers()
            bridge(self.connection, self.server)
        except (OSError, EOFError, ValueError):
            pass
        finally:
            self.server.active.release()


def serve(usb_port=USB_PORT, launch=None):
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as usb:
        usb.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        usb.bind((LOCAL, usb_port))
        usb.listen(2)
        with ThreadingHTTPServer((LOCAL, 0), Viewer) as web:
            web.address = f"{LOCAL}:{web.server_port}"
            web.path = "/" + secrets.token_hex(20) + "/"
            web.usb = usb
            web.done = threading.Event()
            web.active = threading.Lock()
            thread = threading.Thread(target=web.serve_forever, daemon=True)
            thread.start()
            url = "http://" + web.address + web.path
            try:
                if launch is None:
                    print("Luma · Visor USB-C\nSi no se abre el visor, abre otra ventana de "
                          "a-Shell y escribe\ninternalbrowser " + url, flush=True)
                    os.system("internalbrowser " + url)
                else:
                    launch(url, usb.getsockname()[1])
                while not web.done.wait(0.4):
                    pass
            finally:
                web.done.set()
                web.shutdown()
                thread.join()


if __name__ == "__main__":
    try:
        serve()
    except KeyboardInterrupt:
        pass
    except OSError as exc:
        print("No se pudo iniciar Luma. Cierra cualquier otro visor y vuelve a intentarlo.", exc)
