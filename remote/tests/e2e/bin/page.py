"""A web page of a session: page.py <address> [port]. /tick never ends."""
import http.server,socketserver,sys,time
bind=sys.argv[1]; port=int(sys.argv[2]) if len(sys.argv)>2 else 0
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(s):
        s.send_response(200); s.send_header("Content-Type","text/html"); s.end_headers()
        if s.path.startswith("/tick"):
            while True: s.wfile.write(f"tick {time.time():.0f}\n".encode()); s.wfile.flush(); time.sleep(1)
        s.wfile.write(b"job page")
    def log_message(s,*a): pass
class S(socketserver.ThreadingMixIn,http.server.HTTPServer): daemon_threads=True
h=S((bind,port),H); print("port",h.server_address[1],flush=True); h.serve_forever()
