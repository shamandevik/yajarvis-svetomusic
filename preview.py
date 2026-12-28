from pathlib import Path
import base64, os
root = Path(__file__).resolve().parent
data = Path(os.environ.get("PRISM_PREVIEW",root/"frames.bin")).read_bytes()
assert len(data)==(8*45+176)*20*9
out = Path(os.environ.get("PRISM_OUT",root/"dist"))
out.mkdir(exist_ok=True,parents=True)
html = (root/"preview.html").read_text(encoding="utf-8")
(out/"Lite-Logo-Preview.html").write_text(html.replace("DATA_FRAMES",base64.b64encode(data).decode()),encoding="utf-8")
