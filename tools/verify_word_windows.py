"""Render two local synthetic DOCX files using an exclusive Word process on a private Win32 desktop."""
import argparse
import ctypes as C
from pathlib import Path
import tempfile,time,os
import pythoncom
import win32gui
from win32com.client import dynamic
from measure_windows import Desktop,Session,windows_for,send,wait

args_parser=argparse.ArgumentParser(description=__doc__)
args_parser.add_argument("before",type=Path)
args_parser.add_argument("after",type=Path)
args_parser.add_argument("output",type=Path)
args=args_parser.parse_args()
office=Path(os.environ["ProgramFiles"])/"Microsoft Office/root/Office16/WINWORD.EXE"
out=args.output.resolve()
out.mkdir(exist_ok=True,parents=True)
with Desktop() as desktop, tempfile.TemporaryDirectory(prefix="glyph-word-") as tmp:
    proc=Session(office,Path(tmp),["/x","/a","/q","/w"],desktop=desktop)
    app=None
    try:
        end=time.monotonic()+30
        while time.monotonic()<end and app is None:
            if not wait(proc.proc.process,0): raise RuntimeError("Private Word instance exited")
            for handle,_,_,_ in windows_for(proc.desktop,proc.proc.pid):
                matches=[]
                def collect(hwnd,_):
                    if win32gui.GetClassName(hwnd)=="_WwG": matches.append(hwnd)
                    return True
                win32gui.EnumChildWindows(handle,collect,None)
                for hwnd in matches:
                    token=C.c_size_t()
                    if send(hwnd,0x003D,0,-16,2,1500,C.byref(token)) and token.value:
                        try:
                            window=dynamic.Dispatch(pythoncom.ObjectFromLresult(token.value,pythoncom.IID_IDispatch,0))
                            app=window.Application
                            break
                        except pythoncom.com_error: pass
            if app is None: time.sleep(.15)
        if app is None: raise RuntimeError("The private Word desktop did not offer an automation document window")
        app.DisplayAlerts=0
        app.AutomationSecurity=3
        for filename in [args.before.resolve(), args.after.resolve()]:
            doc=app.Documents.Open(str(filename),False,True,False)
            try:
                doc.ExportAsFixedFormat(str(out/(filename.stem+".pdf")),17)
                print(filename.stem,doc.ComputeStatistics(2),"page(s),",doc.Tables.Count,"table(s)",flush=True)
            finally: doc.Close(0)
        print("Word",app.Version,app.Build,flush=True)
    finally:
        try:
            if app is not None: app.Quit(0)
        finally:
            proc.finish()
