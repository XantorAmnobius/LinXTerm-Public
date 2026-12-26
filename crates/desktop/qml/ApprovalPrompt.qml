import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Asks a person about what an agent wants to do. It takes no keys, so typing in a terminal behind it
// cannot answer it by accident, and only clicks here ever answer.
Item {
    id:prompt
    property var manager
    property var state:({pending:[],approve_all:false,logged:0})
    readonly property var request:(state.pending||[])[0]||null
    readonly property bool approveAll:state.approve_all===true
    readonly property int waiting:(state.pending||[]).length
    function call(command,args){return JSON.parse(manager.agent_action(command,JSON.stringify(args||{})))}
    function refresh(){const r=call("approvals",{});if(r.ok)state=r.value;else if(r.value)state=r.value}
    function answer(allow){if(request)call("approval_answer",{id:request.id,allow:allow});refresh()}
    function setApproveAll(on){call("approve_all",{on:on});refresh()}
    signal attention()
    onRequestChanged:if(request)attention()
    readonly property int linesBelow:asked.linesBelow
    Timer {interval:250;repeat:true;running:prompt.enabled;onTriggered:prompt.refresh()}
    Controls.Popup {
        id:panel;objectName:"ApprovalPopup";parent:Controls.Overlay.overlay;modal:false;focus:false;closePolicy:Controls.Popup.NoAutoClose
        visible:prompt.request!==null
        x:parent?Math.max(12,parent.width-width-24):12;y:parent?Math.max(12,parent.height-height-48):12;width:parent?Math.min(560,parent.width-24):560;padding:12
        background:Rectangle {color:AppStyle.Theme.color("#26211a");border.color:AppStyle.Theme.color("#e6b34a");border.width:2;radius:4}
        contentItem:ColumnLayout {spacing:6
            UiLabel {objectName:"ApprovalTitle";text:"An agent is asking to run this"+(prompt.waiting>1?" ("+prompt.waiting+" waiting)":"");font.bold:true;textFormat:Text.PlainText;Layout.fillWidth:true}
            UiLabel {text:prompt.request?prompt.request.tab+" · "+prompt.request.host:"";textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true;color:AppStyle.Theme.color("#c8c8c8");font.pixelSize:AppStyle.Typography.px(11)}
            AskedText {id:asked;objectName:"ApprovalAction";Layout.fillWidth:true;text:prompt.request?prompt.request.action:""}
            UiLabel {text:prompt.request?prompt.request.reason:"";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e6d7b0");font.pixelSize:AppStyle.Typography.px(11)}
            UiLabel {visible:!!prompt.request && prompt.request.near_block;text:prompt.request && prompt.request.reason.startsWith("Risk ")?"Approve All Future Requests does not cover what the risk meter holds.":"Approve All Future Requests does not cover this: it might reach something blocked.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#f5a0a0");font.pixelSize:AppStyle.Typography.px(11)}
            RowLayout {Layout.fillWidth:true;spacing:6
                IconButton {id:denyButton;objectName:"ApprovalDeny";symbol:"cancel";text:"Deny";focusPolicy:Qt.NoFocus;onClicked:prompt.answer(false)}
                IconButton {id:allowButton;objectName:"ApprovalAllow";symbol:"accept";text:"Allow once";focusPolicy:Qt.NoFocus;onClicked:prompt.answer(true)}
                Item {Layout.fillWidth:true}
                IconButton {id:allButton;objectName:"ApprovalAll";symbol:"accept";text:"Approve All Future Requests";focusPolicy:Qt.NoFocus;enabled:!!prompt.request && !prompt.request.near_block
                    ToolTip.visible:hovered;ToolTip.text:"Until you turn it off or close LinXTerm. Blocked commands stay blocked, and what runs is written to the action log.";onClicked:prompt.setApproveAll(true)}
            }
        }
    }
}
