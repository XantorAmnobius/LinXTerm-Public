#!/bin/bash
# Makes crates/desktop/assets/linxterm.icns from linxterm-mac.svg, on a Mac with Qt's `qml` on the path.
# Run it again after changing the drawing, and commit both.
set -euo pipefail
assets=$(cd "$(dirname "$0")/../crates/desktop/assets" && pwd)
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
mkdir "$work/linxterm.iconset"
cat > "$work/draw.qml" <<'QML'
import QtQuick
Window {
    id:window
    visible:true;width:1024;height:1024;color:"transparent"
    property var sizes:[[16,"16x16"],[32,"16x16@2x"],[32,"32x32"],[64,"32x32@2x"],[128,"128x128"],[256,"128x128@2x"],
                        [256,"256x256"],[512,"256x256@2x"],[512,"512x512"],[1024,"512x512@2x"]]
    property int next:0
    Image {id:mark;source:Qt.application.arguments[Qt.application.arguments.length-2];onStatusChanged:if(status===Image.Ready && window.next>0)window.save()}
    Timer {interval:500;running:true;onTriggered:window.save()}
    Timer {interval:20000;running:true;onTriggered:{console.error("ICON_FAIL no picture came");Qt.exit(1)}}
    function save(){
        if(next>=sizes.length){console.log("ICON_DONE");Qt.exit(0);return}
        const size=sizes[next][0]
        if(mark.sourceSize.width!==size){mark.sourceSize=Qt.size(size,size);if(mark.status!==Image.Ready)return}
        const asked=mark.grabToImage(function(picture){
            const file=Qt.application.arguments[Qt.application.arguments.length-1]+"/icon_"+sizes[next][1]+".png"
            if(!picture.saveToFile(file)){console.error("ICON_FAIL "+file);Qt.exit(1);return}
            next++;Qt.callLater(save)
        },Qt.size(size,size))
        if(!asked){console.error("ICON_FAIL the window is not shown");Qt.exit(1)}
    }
}
QML
QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software qml "$work/draw.qml" -- "file://$assets/linxterm-mac.svg" "$work/linxterm.iconset"
iconutil -c icns -o "$assets/linxterm.icns" "$work/linxterm.iconset"
ls -l "$assets/linxterm.icns"
