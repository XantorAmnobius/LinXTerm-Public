import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Dialogs as NativeDialogs
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// A session's audit record: its days, each day's events, whether the day is as
// it was written, a transcript it names, and exporting a day as CSV or JSON lines.
UiDialog {
    id:dialog
    objectName:"AuditDialog"
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    required property var act
    parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:false
    width:Math.min(980,parent?parent.width-40:980);height:Math.min(640,parent?parent.height-40:640)
    title:"Audit record";standardButtons:Dialog.NoButton
    property var sessions:[]
    property string session:""
    property string chosenDay:""
    property var events:[]
    property var verified:({})
    property string transcript:""
    property string message:""
    readonly property var current:sessions.find(s=>s.id===session) || null
    function show(id){
        const r=act("audit_sessions",{});sessions=r.ok?r.value:[]
        session=id && sessions.some(s=>s.id===id)?id:(sessions[0] ? sessions[0].id : "")
        transcript="";message=id && !sessions.some(s=>s.id===id)?"This session has no record yet. Choose what to keep in its settings, on Audit settings.":""
        pickDay(current && current.days.length?current.days[0]:"")
        open()
    }
    function pickDay(day){
        chosenDay=day;events=[];verified={};transcript=""
        if(!day || !session)return
        const r=act("audit_read",{id:session,day:day})
        if(r.ok){events=r.value.events;verified=r.value.verified}else message=r.error
    }
    function time(at){const d=new Date(at*1000);return d.toLocaleTimeString(Qt.locale(),"HH:mm:ss")}
    function openTranscript(path){const r=act("audit_transcript",{id:session,path:path});transcript=r.ok?(r.value.cut?"… (the last 2 MiB)\n":"")+r.value.text:"";message=r.ok?"":r.error}
    contentItem:ColumnLayout {
        spacing:8
        RowLayout {
            Layout.fillWidth:true
            PlainLabel {text:"Session"}
            UiComboBox {objectName:"AuditSession";Layout.preferredWidth:260;model:dialog.sessions.map(s=>s.name);currentIndex:dialog.sessions.findIndex(s=>s.id===dialog.session)
                onActivated:function(i){dialog.session=dialog.sessions[i].id;dialog.pickDay(dialog.sessions[i].days[0] || "")}}
            PlainLabel {visible:!!dialog.current;color:AppStyle.Theme.color("#8f9aa3");font.pixelSize:AppStyle.Typography.px(11);Layout.fillWidth:true;elide:Text.ElideRight
                text:dialog.current?["connections","transcript","files","agents"].filter(k=>dialog.current.choice[k]).map(k=>({connections:"connections",transcript:"transcript",files:"file transfers",agents:"agents' actions"})[k]).join(", ")+" · kept "+dialog.current.choice.keep_days+" days":""}
        }
        RowLayout {
            Layout.fillWidth:true;Layout.fillHeight:true;spacing:8
            Rectangle {
                Layout.preferredWidth:130;Layout.fillHeight:true;color:AppStyle.Theme.color("#1b1b1b");border.color:AppStyle.Theme.color("#3a3a3a");radius:2
                ListView {
                    id:dayList;objectName:"AuditDays";anchors.fill:parent;anchors.margins:2;clip:true;model:dialog.current?dialog.current.days:[]
                    delegate:ItemDelegate {required property string modelData;width:dayList.width;Accessible.name:AppStyle.Typography.textsIn(contentItem);height:AppStyle.Density.rowHeight;padding:0;leftPadding:8
                        background:Rectangle {color:dialog.chosenDay===parent.modelData?AppStyle.Theme.color("#354756"):"transparent"}
                        contentItem:PlainLabel {text:parent.modelData;font.pixelSize:AppStyle.Typography.px(11)}
                        onClicked:dialog.pickDay(modelData)}
                }
            }
            ColumnLayout {
                Layout.fillWidth:true;Layout.fillHeight:true;spacing:4
                PlainLabel {objectName:"AuditVerified";visible:dialog.chosenDay.length>0;Layout.fillWidth:true;wrapMode:Text.WordWrap
                    color:dialog.verified.intact?AppStyle.Theme.color("#8ed49c"):AppStyle.Theme.color("#f08a7a")
                    text:dialog.verified.intact?"This day's "+dialog.verified.lines+" events are as they were written.":"This day's record was changed afterwards, at event "+dialog.verified.line+"."}
                Rectangle {
                    Layout.fillWidth:true;Layout.fillHeight:true;color:AppStyle.Theme.color("#1b1b1b");border.color:AppStyle.Theme.color("#3a3a3a");radius:2
                    ListView {
                        id:eventList;objectName:"AuditEvents";anchors.fill:parent;anchors.margins:2;clip:true;model:dialog.events
                        ScrollBar.vertical:ScrollBar {}
                        delegate:ItemDelegate {
                            id:row;required property var modelData;width:eventList.width;Accessible.name:AppStyle.Typography.textsIn(contentItem);height:Math.max(AppStyle.Density.rowHeight,detail.implicitHeight+6);padding:0;leftPadding:6
                            background:Rectangle {color:row.hovered?AppStyle.Theme.color("#252a2e"):"transparent"}
                            contentItem:RowLayout {spacing:8
                                PlainLabel {text:dialog.time(row.modelData.at);font.family:"monospace";font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#aab4bd");Layout.alignment:Qt.AlignTop}
                                PlainLabel {text:row.modelData.kind;Layout.preferredWidth:90;font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#c9b47a");Layout.alignment:Qt.AlignTop}
                                PlainLabel {id:detail;text:row.modelData.detail || "";wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11)}
                                IconButton {visible:!!row.modelData.file;text:"Transcript";implicitHeight:AppStyle.Density.height-4;onClicked:dialog.openTranscript(row.modelData.file)}
                            }
                        }
                        PlainLabel {anchors.centerIn:parent;visible:!dialog.events.length;text:dialog.chosenDay?"Nothing on this day.":"No record yet.";color:AppStyle.Theme.color("#8f9aa3")}
                    }
                }
                ScrollView {
                    visible:dialog.transcript.length>0;Layout.fillWidth:true;Layout.preferredHeight:180;clip:true
                    TextArea {objectName:"AuditTranscript";text:dialog.transcript;readOnly:true;selectByMouse:true;font.family:"monospace";font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#e2e6e9")
                        background:Rectangle {color:AppStyle.Theme.color("#151515")}}
                }
            }
        }
        RowLayout {
            Layout.fillWidth:true
            PlainLabel {text:dialog.message;visible:text.length>0;color:AppStyle.Theme.color("#e4b16b");Layout.fillWidth:true;wrapMode:Text.WordWrap}
            Item {Layout.fillWidth:!dialog.message.length}
            IconButton {symbol:"export";text:"Export day as CSV…";enabled:dialog.chosenDay.length>0;onClicked:{exportFile.format="csv";exportFile.defaultSuffix="csv";exportFile.nameFilters=["CSV files (*.csv)"];exportFile.selectedFile="";exportFile.open()}}
            IconButton {symbol:"export";text:"Export day as JSON…";enabled:dialog.chosenDay.length>0;onClicked:{exportFile.format="jsonl";exportFile.defaultSuffix="jsonl";exportFile.nameFilters=["JSON lines (*.jsonl)"];exportFile.selectedFile="";exportFile.open()}}
            IconButton {symbol:"cancel";text:"Close";onClicked:dialog.close()}
        }
    }
    UiFileDialog {id:exportFile;property string format:"csv";title:"Export the audit record";fileMode:NativeDialogs.FileDialog.SaveFile
        onAccepted:{const r=dialog.act("audit_export",{id:dialog.session,day:dialog.chosenDay,format:format,path:toPath(selectedFile)});dialog.message=r.ok?"Exported "+r.value.events+" events.":r.error}}
}
