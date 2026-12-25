"""python3 serve.py [port]: the web version (after build.sh), with the game's assets under /assets."""
import http.server, pathlib, sys

here = pathlib.Path(__file__).resolve().parent

class Handler(http.server.SimpleHTTPRequestHandler):
    def translate_path(self, path):
        root = here.parent if path.startswith("/assets/") else here
        self.directory = str(root)
        return super().translate_path(path)

    def log_message(self, *_):
        pass

http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1]) if len(sys.argv) > 1 else 8080), Handler).serve_forever()
