import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Dialogs as NativeDialogs
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Where a server's disk space goes under one folder: the folders inside it by size, which can be
// opened one level at a time, the largest files, and what grew since the last scan of the same
// folder. The connected system measures it with df, du and find; nothing is changed or deleted.
UiDialog {
    id:disk
    objectName:"DiskUsageDialog"
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    required property var panel
    parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:false;closePolicy:Popup.CloseOnEscape
    width:Math.min(900,parent ? parent.width-40 : 900);height:Math.min(640,parent ? parent.height-40 : 640)
    title:"Disk usage";standardButtons:Dialog.NoButton
    property string root:""
    property int job:0
    property bool measuring:false
    property string problem:""
    property var scan:null
    property var previous:null
    property string host:""
    property string shown:""
    property int page:0
    // The connection the scan runs on, kept in case the panel changes tab meanwhile.
    property string target:""

    function measure(path){
        root=path;shown=path;scan=null;previous=null;problem="";page=0;target=panel.activeId
        const result=panel.submit({op:"disk_usage",path:path})
        if(!result.ok){problem=result.error || panel.error;measuring=false;open();return false}
        job=result.job_id;measuring=true;open();return true
    }
    function poll(){
        const s=panel.activeId===target?panel.snapshot:{}
        if(s.job && s.job.id===job && s.job.state==="running")return
        const result=panel.call("disk_read",{id:target,job:job})
        measuring=false
        if(result.ok){scan=result.scan;previous=result.previous;host=result.host;shown=scan.root;return}
        problem=s.job && s.job.id===job && s.job.state!=="complete"?s.job.message:result.error
    }
    Timer {interval:400;repeat:true;running:disk.measuring && disk.visible;onTriggered:disk.poll()}
    function stop(){panel.call("cancel",{id:target});measuring=false;problem="The scan was stopped."}
    onClosed:{if(measuring)stop()}

    function parentOf(path){const at=path.lastIndexOf("/");return at<=0?"/":path.slice(0,at)}
    function nameOf(path){return path===shown?path:path.slice(path.lastIndexOf("/")+1)}
    readonly property var folderSizes:{const map={};(scan?scan.folders:[]).forEach(f=>map[f.path]=f.kib);return map}
    readonly property var children:{
        if(!scan)return []
        return scan.folders.filter(f=>f.path!==shown && parentOf(f.path)===shown).sort((a,b)=>b.kib-a.kib)
    }
    readonly property real shownKib:folderSizes[shown] || 0
    function hasChildren(path){return !!scan && scan.folders.some(f=>f.path!==path && parentOf(f.path)===path)}
    function size(kib){
        const units=["KiB","MiB","GiB","TiB"];let v=kib,i=0
        while(v>=1024 && i<units.length-1){v/=1024;i++}
        return (v>=100||i===0?Math.round(v):v.toFixed(1))+" "+units[i]
    }
    function growth(path,kib){
        if(!previous || previous.folders[path]===undefined)return previous?"new":""
        const d=kib-previous.folders[path]
        return d===0?"no change":(d>0?"+":"−")+size(Math.abs(d))
    }
    function when(seconds){return new Date(seconds*1000).toLocaleString(Qt.locale(),Locale.ShortFormat)}
    function csv(){
        const quote=v=>'"'+String(v).replace(/"/g,'""')+'"'
        const lines=["Folder,KiB,Change since last scan (KiB)"]
        scan.folders.forEach(f=>lines.push([quote(f.path),f.kib,previous && previous.folders[f.path]!==undefined?f.kib-previous.folders[f.path]:""].join(",")))
        lines.push("","File,Bytes,Modified")
        scan.files.forEach(f=>lines.push([quote(f.path),f.bytes,f.modified?new Date(f.modified*1000).toISOString():""].join(",")))
        return lines.join("\n")+"\n"
    }
    function exportTo(path){
        const written=JSON.parse(panel.manager.action("save_text",JSON.stringify({path:path,text:csv()})))
        problem=written.ok?"":"Not exported: "+written.error
        return written.ok
    }
    UiFileDialog {id:exportDialog;title:"Export disk usage";fileMode:NativeDialogs.FileDialog.SaveFile;nameFilters:["CSV files (*.csv)"]
        onAccepted:disk.exportTo(disk.panel.manager.local_file_path(selectedFile.toString()))}

    contentItem:ColumnLayout {
        spacing:8
        PlainLabel {
            Layout.fillWidth:true;wrapMode:Text.WrapAnywhere;maximumLineCount:2;elide:Text.ElideRight;font.bold:true
            text:disk.root+(disk.host?" on "+disk.host:"")
        }
        PlainLabel {
            visible:!!disk.scan;Layout.fillWidth:true;wrapMode:Text.WordWrap
            text:!disk.scan?"":disk.scan.filesystem.total_kib>0?"The filesystem at "+disk.scan.filesystem.mount+" ("+disk.scan.filesystem.name+") has "+disk.size(disk.scan.filesystem.used_kib)+" used of "+disk.size(disk.scan.filesystem.total_kib)+" ("+Math.round(100*disk.scan.filesystem.used_kib/disk.scan.filesystem.total_kib)+"%), "+disk.size(disk.scan.filesystem.available_kib)+" free.":"The filesystem's size was not reported."
        }
        Rectangle {
            visible:!!disk.scan && disk.scan.filesystem.total_kib>0;Layout.fillWidth:true;height:8;radius:3;color:AppStyle.Theme.color("#2a2a2a")
            Rectangle {height:parent.height;radius:3;width:disk.scan && disk.scan.filesystem.total_kib>0?parent.width*disk.scan.filesystem.used_kib/disk.scan.filesystem.total_kib:0
                color:disk.scan && disk.scan.filesystem.used_kib/Math.max(1,disk.scan.filesystem.total_kib)>=0.9?AppStyle.Theme.color("#d0603a"):AppStyle.Theme.color("#5f8fb0")}
        }
        PlainLabel {
            visible:text.length>0;Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#c9b47a")
            text:disk.measuring?"Measuring… this can take a while on a large folder.":disk.problem.length?disk.problem:disk.scan && disk.scan.incomplete?"Some folders could not be read by this account; their sizes are what it can see.":disk.previous?"Changes are against the scan of "+disk.when(disk.previous.at)+".":disk.scan?"The next scan of this folder will show what grew.":""
        }
        TabBar {
            id:pages;visible:!!disk.scan;Layout.fillWidth:true;currentIndex:disk.page;onCurrentIndexChanged:disk.page=currentIndex
            TabButton {text:"Folders"}
            TabButton {text:"Largest files"}
        }
        RowLayout {
            visible:!!disk.scan && disk.page===0;Layout.fillWidth:true;spacing:6
            IconButton {objectName:"DiskUp";symbol:"parent";text:"Up";enabled:disk.shown!==disk.root;onClicked:disk.shown=disk.parentOf(disk.shown)}
            PlainLabel {Layout.fillWidth:true;elide:Text.ElideMiddle;text:disk.shown+" · "+disk.size(disk.shownKib)}
        }
        ListView {
            id:folderList;objectName:"DiskFolders"
            visible:!!disk.scan && disk.page===0;Layout.fillWidth:true;Layout.fillHeight:true;clip:true
            model:disk.children
            ScrollBar.vertical:ScrollBar {}
            delegate:Rectangle {
                required property var modelData
                required property int index
                width:folderList.width-12;height:AppStyle.Density.rowHeight+4
                color:rowMouse.containsMouse?AppStyle.Theme.color("#2b3238"):index%2?AppStyle.Theme.color("#222222"):"transparent"
                RowLayout {
                    anchors.fill:parent;anchors.leftMargin:4;anchors.rightMargin:4;spacing:8
                    PlainLabel {text:disk.nameOf(modelData.path)+(disk.hasChildren(modelData.path)?"  ▸":"");Layout.fillWidth:true;Layout.preferredWidth:3;elide:Text.ElideMiddle}
                    Rectangle {
                        Layout.preferredWidth:200;height:10;radius:3;color:AppStyle.Theme.color("#2a2a2a")
                        Rectangle {height:parent.height;radius:3;width:parent.width*Math.min(1,modelData.kib/Math.max(1,disk.shownKib));color:AppStyle.Theme.color("#5f8fb0")}
                    }
                    PlainLabel {text:disk.size(modelData.kib);Layout.preferredWidth:90;horizontalAlignment:Text.AlignRight}
                    PlainLabel {text:Math.round(100*modelData.kib/Math.max(1,disk.shownKib))+"%";Layout.preferredWidth:44;horizontalAlignment:Text.AlignRight;color:AppStyle.Theme.color("#aaaaaa")}
                    PlainLabel {text:disk.growth(modelData.path,modelData.kib);Layout.preferredWidth:100;horizontalAlignment:Text.AlignRight
                        color:text.indexOf("+")===0?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#aaaaaa")}
                }
                MouseArea {id:rowMouse;anchors.fill:parent;hoverEnabled:true;onDoubleClicked:{if(disk.hasChildren(modelData.path))disk.shown=modelData.path}}
            }
        }
        ListView {
            id:fileList;objectName:"DiskFiles"
            visible:!!disk.scan && disk.page===1;Layout.fillWidth:true;Layout.fillHeight:true;clip:true
            model:disk.scan?disk.scan.files:[]
            ScrollBar.vertical:ScrollBar {}
            delegate:Rectangle {
                required property var modelData
                required property int index
                width:fileList.width-12;height:AppStyle.Density.rowHeight+4
                color:index%2?AppStyle.Theme.color("#222222"):"transparent"
                RowLayout {
                    anchors.fill:parent;anchors.leftMargin:4;anchors.rightMargin:4;spacing:8
                    FileIcon {Layout.preferredWidth:16;Layout.preferredHeight:16;manager:disk.panel.manager;name:modelData.path.split(/[\\/]/).pop()}
                    PlainLabel {text:modelData.path;Layout.fillWidth:true;elide:Text.ElideMiddle}
                    PlainLabel {text:disk.size(Math.round(modelData.bytes/1024));Layout.preferredWidth:90;horizontalAlignment:Text.AlignRight}
                    PlainLabel {text:modelData.modified?disk.when(modelData.modified):"";Layout.preferredWidth:150;color:AppStyle.Theme.color("#aaaaaa")}
                }
            }
        }
        Item {visible:!disk.scan;Layout.fillHeight:true;Layout.fillWidth:true}
        RowLayout {
            Layout.alignment:Qt.AlignHCenter
            IconButton {objectName:"DiskMeasure";symbol:"refresh";text:disk.measuring?"Stop":"Measure again";onClicked:disk.measuring?disk.stop():disk.measure(disk.root)}
            IconButton {objectName:"DiskOpen";symbol:"folder";text:"Show in the file panel";enabled:!!disk.scan;onClicked:{disk.panel.navigate(disk.shown);disk.close()}}
            IconButton {objectName:"DiskExport";symbol:"download";text:"Export CSV…";enabled:!!disk.scan;onClicked:exportDialog.open()}
            IconButton {symbol:"cancel";text:"Close";onClicked:disk.close()}
        }
    }
}
