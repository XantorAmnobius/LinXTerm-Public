import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// The busiest processes of a monitored system, by processor and by memory, read from /proc over
// the connection's file channel while the window is open. Nothing is stopped or changed.
UiDialog {
    id:procs
    objectName:"ProcessesDialog"
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    required property var strip
    parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:false
    width:Math.min(820,parent ? parent.width-40 : 820);height:Math.min(520,parent ? parent.height-40 : 520)
    title:"Top processes";standardButtons:Dialog.NoButton
    // The connection the window reads, kept in case the window's tab changes meanwhile.
    property string target:""
    property string sortKey:"cpu_percent"
    property bool descending:true
    readonly property var columns:[
        {key:"pid",label:"PID",width:64,right:true},{key:"name",label:"Name",width:0},{key:"user",label:"User",width:110},
        {key:"cpu_percent",label:"CPU %",width:70,right:true},{key:"memory_kib",label:"Memory",width:90,right:true},
        {key:"open_files",label:"Open files",width:80,right:true},{key:"state",label:"State",width:50}]
    readonly property var processes:target===strip.activeId?(strip.sample.processes || []):[]
    readonly property var sorted:{
        const key=sortKey,sign=descending?-1:1
        return processes.slice().sort((a,b)=>{
            const x=a[key],y=b[key]
            if(x===y)return a.pid-b.pid
            if(x===null || x===undefined)return 1
            if(y===null || y===undefined)return -1
            return (typeof x==="string"?x.localeCompare(y):x-y)*sign
        })
    }
    function want(on){if(target.length)strip.manager.sftp_action("monitoring_processes",JSON.stringify({id:target,enabled:on}),"")}
    function show(){if(target.length && target!==strip.activeId)want(false);target=strip.activeId;want(true);open()}
    function sortBy(key){if(sortKey===key)descending=!descending;else{sortKey=key;descending=key!=="name" && key!=="user" && key!=="state"}}
    function cell(p,key){
        const v=p[key]
        if(key==="cpu_percent")return v===null || v===undefined?"…":v.toFixed(1)
        if(key==="memory_kib")return strip.bytes(v*1024)
        if(v===null || v===undefined)return "—"
        return String(v)
    }
    onClosed:{want(false);target=""}
    Connections {target:procs.strip;function onActiveIdChanged(){if(procs.visible)procs.close()}}

    contentItem:ColumnLayout {
        spacing:6
        PlainLabel {
            Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#aaaaaa")
            text:(procs.strip.sample.hostname || "This system")+": the "+procs.processes.length+" busiest by processor and by memory. CPU % is of one processor since the last sample, as top shows it; the first sample has none yet. Open files are counted where this account may read them."
        }
        Rectangle {
            Layout.fillWidth:true;height:AppStyle.Density.rowHeight+4;color:AppStyle.Theme.color("#2a2a2a")
            RowLayout {
                anchors.fill:parent;anchors.leftMargin:4;anchors.rightMargin:16;spacing:8
                Repeater {model:procs.columns
                    PlainLabel {required property var modelData;objectName:"ProcessColumn-"+modelData.key
                        text:modelData.label+(procs.sortKey===modelData.key?(procs.descending?" ▾":" ▴"):"");font.bold:true
                        Layout.fillWidth:!modelData.width;Layout.preferredWidth:modelData.width || 100;horizontalAlignment:modelData.right?Text.AlignRight:Text.AlignLeft;elide:Text.ElideRight
                        MouseArea {anchors.fill:parent;cursorShape:Qt.PointingHandCursor;onClicked:procs.sortBy(modelData.key)}}
                }
            }
        }
        ListView {
            id:list;objectName:"ProcessList"
            Layout.fillWidth:true;Layout.fillHeight:true;clip:true
            model:procs.sorted
            ScrollBar.vertical:ScrollBar {}
            delegate:Rectangle {
                id:row
                required property var modelData
                required property int index
                width:list.width-12;height:AppStyle.Density.rowHeight+4
                color:index%2?AppStyle.Theme.color("#222222"):"transparent"
                RowLayout {
                    anchors.fill:parent;anchors.leftMargin:4;anchors.rightMargin:4;spacing:8
                    Repeater {model:procs.columns
                        PlainLabel {required property var modelData;text:procs.cell(row.modelData,modelData.key)
                            Layout.fillWidth:!modelData.width;Layout.preferredWidth:modelData.width || 100;horizontalAlignment:modelData.right?Text.AlignRight:Text.AlignLeft;elide:Text.ElideRight}
                    }
                }
            }
        }
        PlainLabel {
            visible:!procs.processes.length;Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#c9b47a")
            text:"Reading /proc on the next sample…"
        }
        RowLayout {
            Layout.alignment:Qt.AlignHCenter
            IconButton {objectName:"ProcessesCopy";symbol:"copy";text:"Copy as text";enabled:procs.processes.length>0
                onClicked:procs.strip.copyRequested(procs.columns.map(c=>c.label).join("\t")+"\n"+procs.sorted.map(p=>procs.columns.map(c=>procs.cell(p,c.key)).join("\t")).join("\n")+"\n")}
            IconButton {symbol:"cancel";text:"Close";onClicked:procs.close()}
        }
    }
}
