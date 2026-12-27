#!/usr/bin/env python3
"""Draws the pictures of the Microsoft Store package from linxterm.svg, each at its own size.

    make-store-icons.py            with the Qt kit in LINXTERM_QT

Run it again after changing the drawing, and commit the pictures in crates/desktop/assets/store."""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ASSETS = Path(__file__).resolve().parents[1] / 'crates/desktop/assets'
# The names Windows chooses from, by the screen's scale or the size a list shows.
PICTURES = {
    'StoreLogo.scale-100': 50, 'StoreLogo.scale-200': 100,
    'Square150x150Logo.scale-100': 150, 'Square150x150Logo.scale-200': 300,
    'Square44x44Logo.scale-100': 44, 'Square44x44Logo.scale-200': 88,
    **{f'Square44x44Logo.targetsize-{n}{form}': n for n in (16, 24, 32, 48, 256) for form in ('', '_altform-unplated', '_altform-lightunplated')},
}
DRAW = '''import QtQuick
Window {
    id:window
    visible:true;width:1024;height:1024;color:"transparent"
    readonly property var given:Qt.application.arguments.slice(-3)
    property var sizes:given[2].split(",").map(Number)
    property int next:0
    property bool busy:false
    Image {id:mark;source:window.given[0]}
    Timer {interval:20;running:true;repeat:true;onTriggered:window.save()}
    Timer {interval:20000;running:true;onTriggered:window.fail("no picture came")}
    function fail(why){console.error("ICON_FAIL "+why);Qt.exit(1)}
    function save(){
        if(busy)return
        if(next>=sizes.length){Qt.exit(0);return}
        const size=sizes[next]
        if(mark.sourceSize.width!==size){mark.sourceSize=Qt.size(size,size);return}
        if(mark.status!==Image.Ready)return
        busy=true
        if(!mark.grabToImage(function(picture){
            if(!picture.saveToFile(given[1]+"/"+size+".png")){fail("a picture was not saved");return}
            next++;busy=false
        },Qt.size(size,size)))fail("the window is not shown")
    }
}
'''


def main():
    qt = os.environ.get('LINXTERM_QT') or sys.exit('Set LINXTERM_QT to the Qt kit.')
    sizes = sorted(set(PICTURES.values()))
    env = dict(os.environ, QT_QPA_PLATFORM='offscreen', QT_QUICK_BACKEND='software', PATH=f'{qt}/bin{os.pathsep}{os.environ["PATH"]}')
    (ASSETS / 'store').mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as work:
        (Path(work) / 'draw.qml').write_text(DRAW, encoding='utf-8')
        subprocess.run([f'{qt}/bin/qml', f'{work}/draw.qml', '--', (ASSETS / 'linxterm.svg').as_uri(), work, ','.join(map(str, sizes))], env=env, check=True, timeout=60)
        for name, size in PICTURES.items():
            (ASSETS / 'store' / f'{name}.png').write_bytes((Path(work) / f'{size}.png').read_bytes())
    print(f'{len(PICTURES)} pictures in {ASSETS / "store"}')


if __name__ == '__main__':
    main()
