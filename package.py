"""Build the two ZIPs from Cargo's static release builds and validate their ELF headers."""
import hashlib
import json
import os
from pathlib import Path
import struct
import zipfile

src = Path(__file__).resolve().parent
target = Path(os.environ.get("CARGO_TARGET_DIR",src/"target"))
out = Path(os.environ.get("PRISM_OUT",src/"dist"))
out.mkdir(parents=True,exist_ok=True)
manifest=json.loads((src/"plugin.json").read_bytes())
assert manifest["kind"]=="rust" and manifest["api"]==2 and manifest["min_core"]=="0.11.8"
assert set(manifest["provides"])=={"tools","commands","events"}
assert manifest["permissions"]==["spectrum"] and not manifest["network_allow"]
assert len(manifest["actions"])==16
assert {x["id"] for x in manifest["actions"]}=={"audio","check","rainbow","chase","rgb","custom","stop","lava","aurora","ocean","fire","sunset","cosmos","prism","silk","tour"}
assert len({x["key"] for x in manifest["settings"]})==len(manifest["settings"])==33
for f in manifest["settings"]:
    if f["type"]=="range":
        assert f["min"]<=f["default"]<=f["max"] and (f["default"]-f["min"])%f["step"]==0
    elif f["type"]=="select": assert f["default"] in f["options"]
for arch,triple,cls,machine in [("arm64","aarch64-unknown-linux-musl",2,183),
                               ("armv7","armv7-unknown-linux-musleabihf",1,40)]:
    binary=(target/triple/"release"/manifest["main"]).read_bytes()
    assert binary[:6]==b"\x7fELF"+bytes([cls,1])
    assert struct.unpack_from("<H",binary,18)[0]==machine
    off=struct.unpack_from("<Q" if cls==2 else "<I",binary,32 if cls==2 else 28)[0]
    size,n=struct.unpack_from("<HH",binary,54 if cls==2 else 42)
    assert n>0 and size>0
    types=[struct.unpack_from("<I",binary,off+i*size)[0] for i in range(n)]
    assert 3 not in types, "binary requires interpreter"
    if cls==1:
        assert struct.unpack_from("<I",binary,36)[0]&0x400, "ARM hard float required"
    m={**manifest,"arch":arch}
    p=out/f"lite-logo-1.2.0-{arch}.zip"
    with zipfile.ZipFile(p,"w",compression=zipfile.ZIP_DEFLATED,compresslevel=9) as z:
        z.writestr("plugin.json",json.dumps(m,ensure_ascii=False,indent=2).encode())
        z.writestr(m["main"],binary)
    with zipfile.ZipFile(p) as z:
        assert z.testzip() is None and z.namelist()==["plugin.json",m["main"]]
        assert json.loads(z.read("plugin.json"))["arch"]==arch
        assert z.read(m["main"])==binary
        print(p.name,"zip",p.stat().st_size,"raw",sum(i.file_size for i in z.infolist()),
              "machine",machine,"SHA-256",hashlib.sha256(p.read_bytes()).hexdigest())
