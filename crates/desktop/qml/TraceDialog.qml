import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Help › Record a trace: start a trace, make the problem happen, stop it, and send
// the saved file with a report. A trace holds application details only; see README.txt in it.
UiDialog {
    id:dialog
    objectName:"TraceDialog"
    property var manager
    property var view:({recording:false,saved:[]})
    property string error:""
    property string lastSaved:""
    property string reviewName:""
    property string reviewText:""
    signal recordingChanged(bool recording)
    component HelpText: UiLabel { textFormat:Text.PlainText; wrapMode:Text.WordWrap; Layout.fillWidth:true; color:AppStyle.Theme.color("#aaaaaa"); font.pixelSize:AppStyle.Typography.px(11) }
    modal:false;title:"Record a trace";standardButtons:Dialog.NoButton
    function call(name,args){return JSON.parse(manager.action(name,JSON.stringify(args||{})))}
    function refresh(){const r=call("trace_status");if(r.ok)view=r.value;return r}
    function start(keep){const r=call("trace_start",{keep_after_restart:keep===true});error=r.ok?"":r.error;refresh();if(r.ok){lastSaved="";recordingChanged(true)}return r}
    function stop(){const r=call("trace_stop");error=r.ok?"":r.error;refresh();if(r.ok){lastSaved=r.value.name;recordingChanged(false)}return r}
    function review(name){
        const r=call("trace_review",{name:name});if(!r.ok){error=r.error;return r}
        reviewName=name;reviewText=r.value.files.map(f=>"===== "+f.name+(f.cut?" (first part only)":"")+" =====\n"+f.text).join("\n")
        return r
    }
    function remove(name){const r=call("trace_delete",{name:name});error=r.ok?"":r.error;if(r.ok&&reviewName===name){reviewName="";reviewText=""}if(r.ok&&lastSaved===name)lastSaved="";refresh();return r}
    function folderUrl(){return "file:///"+String(view.folder||"").replace(/\\/g,"/").replace(/^\/+/,"")}
    function showFolder(){Qt.openUrlExternally(folderUrl())}
    // The issue page, with the version and system filled in; the file is attached by the person.
    function report(name){const r=call("trace_report",{name:name||""});if(!r.ok){error=r.error;return r}showFolder();Qt.openUrlExternally(r.value);return r}
    function sizeText(bytes){return bytes>=1048576?(bytes/1048576).toFixed(1)+" MB":Math.max(1,Math.round(bytes/1024))+" KB"}
    function since(ms){if(!ms)return "";const d=new Date(ms);return d.toLocaleString(Qt.locale(),Locale.ShortFormat)}
    onAboutToShow:{error="";refresh()}
    Timer { interval:2000; repeat:true; running:dialog.visible; onTriggered:dialog.refresh() }
    contentItem: ColumnLayout { spacing:8
        HelpText { text:"When you can make a problem happen again: start a trace, do what makes it happen, then stop the trace. LinXTerm saves one file to attach to your report." }
        HelpText { text:"A trace holds application details only: what LinXTerm did and how long it took, connections' states, notices, Qt's warnings, crashes, the versions and the settings. It holds no passwords, keys, terminal text or screen pictures, and host names, user names, addresses, paths and session names are replaced by labels. Review shows everything it holds." }
        UiLabel { objectName:"TraceState"; Layout.fillWidth:true; wrapMode:Text.WordWrap; textFormat:Text.PlainText; font.bold:true
            text:dialog.view.recording ? "Recording since "+dialog.since(dialog.view.started_ms)+(dialog.view.keep_after_restart?", and after LinXTerm restarts until stopped.":".") : "Not recording." }
        UiCheckBox { id:keepBox; objectName:"TraceKeep"; visible:!dialog.view.recording; text:"Keep tracing after LinXTerm restarts, for a problem as it starts or a crash" }
        RowLayout { spacing:6
            IconButton { objectName:"TraceStart"; symbol:"record"; text:"Start trace"; visible:!dialog.view.recording; onClicked:dialog.start(keepBox.checked) }
            IconButton { objectName:"TraceStop"; symbol:"stop"; text:"Stop and save"; visible:dialog.view.recording; onClicked:dialog.stop() }
            IconButton { symbol:"folder"; text:"Show traces"; onClicked:dialog.showFolder() }
        }
        UiLabel { objectName:"TraceSaved"; visible:dialog.lastSaved.length>0; Layout.fillWidth:true; wrapMode:Text.WordWrap; textFormat:Text.PlainText; color:AppStyle.Theme.color("#9cdb7d")
            text:"Saved as "+dialog.lastSaved+". Review it if you like, then report the problem and attach the file." }
        RowLayout { spacing:6; visible:dialog.lastSaved.length>0
            IconButton { symbol:"view"; text:"Review"; onClicked:dialog.review(dialog.lastSaved) }
            IconButton { objectName:"TraceReport"; symbol:"globe"; text:"Report the problem…"; onClicked:dialog.report(dialog.lastSaved) }
        }
        UiLabel { text:"Saved traces"; font.bold:true; visible:(dialog.view.saved||[]).length>0 }
        ListView {
            id:savedList; objectName:"TraceSavedList"
            Layout.fillWidth:true; Layout.preferredHeight:Math.min(contentHeight,140); clip:true; visible:count>0
            model:dialog.view.saved||[]
            boundsBehavior:Flickable.StopAtBounds
            delegate: RowLayout { required property var modelData; width:savedList.width; spacing:4
                UiLabel { Layout.fillWidth:true; elide:Text.ElideMiddle; textFormat:Text.PlainText; text:modelData.name+" · "+dialog.sizeText(modelData.bytes) }
                UiToolButton { text:"Review"; onClicked:dialog.review(modelData.name) }
                UiToolButton { text:"Report…"; onClicked:dialog.report(modelData.name) }
                UiToolButton { text:"Delete"; onClicked:dialog.remove(modelData.name) }
            }
        }
        UiLabel { visible:dialog.reviewName.length>0; text:"What "+dialog.reviewName+" holds"; font.bold:true; Layout.fillWidth:true; elide:Text.ElideMiddle }
        ScrollView {
            visible:dialog.reviewName.length>0
            Layout.fillWidth:true; Layout.preferredHeight:220
            TextArea { objectName:"TraceReview"; readOnly:true; selectByMouse:true; wrapMode:TextEdit.WrapAnywhere; textFormat:TextEdit.PlainText; text:dialog.reviewText; font.family:"monospace"; font.pixelSize:AppStyle.Typography.px(10); color:AppStyle.Theme.windowText; background:Rectangle{color:AppStyle.Theme.base} }
        }
        UiLabel { objectName:"TraceError"; visible:dialog.error.length>0; text:dialog.error; textFormat:Text.PlainText; wrapMode:Text.WordWrap; Layout.fillWidth:true; color:AppStyle.Theme.color("#e4b16b") }
        DialogButtonBox { Layout.fillWidth:true; standardButtons:DialogButtonBox.Close; onRejected:dialog.close() }
    }
}
