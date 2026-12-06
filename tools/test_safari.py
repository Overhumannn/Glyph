"""Run persistence and Rust codec checks in Apple's installed Safari using safaridriver."""
import argparse
import base64
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import subprocess
import threading
import time
from urllib.request import Request, urlopen


def call(route, data=None, method=None):
    request = Request("http://127.0.0.1:4444"+route,
                      None if data is None else json.dumps(data).encode(),
                      headers={"Content-Type":"application/json"},method=method)
    with urlopen(request,timeout=45) as response:
        return json.load(response)["value"]


def until(fn,timeout=20):
    end=time.monotonic()+timeout
    while time.monotonic() < end:
        try:
            if value := fn(): return value
        except OSError:
            pass
        time.sleep(.15)
    raise TimeoutError("Safari did not reach the expected state")


if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("html",type=Path)
    args=parser.parse_args()
    server=ThreadingHTTPServer(("127.0.0.1",0),partial(SimpleHTTPRequestHandler,directory=str(args.html.resolve().parent)))
    threading.Thread(target=server.serve_forever,daemon=True).start()
    driver=subprocess.Popen(["safaridriver","-p","4444"])
    session=None
    try:
        until(lambda:call("/status"))
        capabilities=call("/session",{"capabilities":{"alwaysMatch":{"browserName":"safari"}}})
        session="/session/"+capabilities["sessionId"]
        def js(script,*args):
            return call(session+"/execute/sync",{"script":script,"args":args})
        def element(css):
            result=call(session+"/element",{"using":"css selector","value":css})
            return session+"/element/"+next(iter(result.values()))
        call(session+"/url",{"url":f"http://127.0.0.1:{server.server_port}/{args.html.name}"})
        until(lambda:js("return document.querySelector('#status').textContent.includes('Локальная библиотека')"))
        call(element("#new")+"/click",{})
        call(element("#sheet")+"/value",{"text":"Safari проверка 一"})
        until(lambda:js("return document.querySelector('#status').textContent.includes('Сохранено в этом браузере')"))
        call(session+"/refresh",{})
        until(lambda:js("return document.querySelector('.doc-card') !== null"))
        call(element(".doc-card")+"/click",{})
        until(lambda:js("return document.querySelector('#sheet').textContent.includes('Safari проверка 一')"))
        fixture=Path(__file__).resolve().parents[1]/"crates/formats/tests/fixtures/structured-word.docx"
        result=call(session+"/execute/async",{"script":"""
          const done=arguments[arguments.length-1];
          const input=Uint8Array.from(atob(arguments[0]),x=>x.charCodeAt(0));
          (async()=>{const [doc]=JSON.parse(new TextDecoder().decode(await glyphCodec(10,input.slice())));
          const packed=await glyphCodec(7,new TextEncoder().encode(JSON.stringify(doc)));
          done(packed.length===input.length && packed.every((x,i)=>x===input[i]));})().catch(e=>done(String(e)));
        ""","args":[base64.b64encode(fixture.read_bytes()).decode()]})
        if result is not True: raise RuntimeError(f"Safari Word round trip failed: {result}")
        print("Safari",capabilities["capabilities"].get("browserVersion"),"Unicode input, reload, local storage and unchanged DOCX passed")
    finally:
        try:
            if session: call(session,method="DELETE")
        finally:
            driver.terminate();driver.wait(timeout=8);server.shutdown();server.server_close()
