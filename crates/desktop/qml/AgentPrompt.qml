import QtQuick
import QtQuick.Window
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// The small approval window: LinXTerm started by an agent's adapter that is not
// attached to the LinXTerm window. It shows what the agent asks to run, one request at a time. It
// appears without taking the focus, so typing elsewhere cannot answer it, and nothing answers it in
// the first second after a request appears. Closing it refuses everything waiting in it. While
// Approve all is on it stays as a strip that says so, with a button that stops it.
// For a screen reader it says what is asked when a request appears, and once shown
// a person can switch to it (Alt+Tab, or the taskbar) and answer with Tab and Space; Enter does nothing.
// Where a screen reader is running, it takes the focus when it appears, on the command.
Window {
    id:win
    // This program shows no other window.
    objectName:"LinXTermMainWindow"
    title:win.request || !win.approvingAll?"An agent is asking":"Approving everything from an agent"
    width:560;height:(win.request?content.implicitHeight:allStrip.implicitHeight)+24
    minimumWidth:420;minimumHeight:80
    flags:Qt.Window|Qt.WindowTitleHint|Qt.WindowCloseButtonHint|Qt.WindowStaysOnTopHint|Qt.WindowDoesNotAcceptFocus
    color:AppStyle.Theme.color("#26211a")
    visible:false
    SessionManager {id:manager}
    property var state:({pending:[],ended:false})
    readonly property var request:(state.pending||[])[0]||null
    readonly property int waiting:(state.pending||[]).length
    readonly property bool approvingAll:state.approving_all===true
    property real shownId:0
    property bool armed:false
    // The adapter has gone: closing is then allowed, so that the program can end.
    property bool ending:false
    // Shown without the focus; switchable to once shown (see focusable below).
    property bool openedWithoutFocus:false
    function say(text){try{content.Accessible.announce(text)}catch(e){}}
    // Qt 6.8 and later announce; Qt 6.4 does not.
    readonly property bool canAnnounce:{try{return typeof content.Accessible.announce==="function"}catch(e){return false}}
    function call(command,args){return JSON.parse(manager.prompt_action(command,JSON.stringify(args||{})))}
    function refresh(){
        const r=call("state",{});if(r.ok)state=r.value
        if(state.ended){ending=true;Qt.quit();return}
        const id=request?request.id:0
        if(id!==shownId){
            shownId=id;armed=false
            if(request){armTimer.restart();announceTimer.restart()}
        }
        const wanted=!!request||approvingAll
        if(wanted&&!visible){
            // With a screen reader running, it takes the focus, or it would not be heard:
            // it opens on the command, which takes no keys, its buttons wait a second, and Enter does nothing.
            const reader=state.screen_reader===true
            if(reader)flags=flags&~Qt.WindowDoesNotAcceptFocus
            else flags=flags|Qt.WindowDoesNotAcceptFocus
            openedWithoutFocus=!reader
            x=Screen.virtualX+Screen.width-width-24;place();show()
            if(reader){raise();requestActivate()}else focusable.restart()
            if(request)alert(0)
        }
        else if(!wanted&&visible)hide()
    }
    // Kept at the bottom right of its screen as it grows and shrinks.
    function place(){y=Screen.virtualY+Screen.height-height-72}
    onHeightChanged:if(visible)place()
    function answer(allow,all){
        if(!request||!armed)return
        call("answer",{id:request.id,allow:allow,approve_all:!!all});refresh()
    }
    // Hidden rather than closed: closing the last window would end the program, and the agent with it.
    // Closing refuses what waits and ends Approve all.
    onClosing:(close)=>{if(ending)return;close.accepted=false;call("deny_all",{});shownId=0;hide()}
    Timer {id:armTimer;interval:1000;onTriggered:win.armed=true}
    // Once it is up without the focus, it can be switched to on purpose.
    Timer {id:focusable;interval:600;onTriggered:if(win.visible)win.flags=win.flags&~Qt.WindowDoesNotAcceptFocus}
    // Said once the window is up, for a screen reader: the window does not take the focus, so it would not be heard otherwise.
    Timer {id:announceTimer;interval:300;onTriggered:if(win.request){const why=win.request.reason.trim();win.say(win.request.agent+" is asking to run: "+win.request.action.slice(0,300)+(win.request.action.length>300?", and more: read all of it before you answer":"")+". "+why+(/[.!?]$/.test(why)?" ":". ")+(win.active?"Tab to Deny, Allow once or Approve all.":"Switch to the window "+win.title+" to answer."))}}
    // Switched to: the command first, then the buttons.
    onActiveChanged:if(active && request && !actionBox.area.activeFocus)actionBox.area.forceActiveFocus()
    Timer {interval:200;running:true;repeat:true;onTriggered:win.refresh()}
    ColumnLayout {
        id:allStrip;anchors.fill:parent;anchors.margins:12;spacing:6;visible:!win.request && win.approvingAll
        UiLabel {objectName:"AgentPromptApprovingAll";text:"Approving everything "+(win.state.agent?win.state.agent:"this agent")+" asks, until it stops";font.bold:true;textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true}
        UiLabel {text:"Blocked commands stay blocked, and what runs is written to the action log.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#c8c8c8");font.pixelSize:AppStyle.Typography.px(11)}
        RowLayout {Layout.fillWidth:true
            Item {Layout.fillWidth:true}
            IconButton {id:stopButton;objectName:"AgentPromptStopAll";symbol:"cancel";text:"Stop approving all";focusPolicy:Qt.TabFocus;onClicked:{win.call("stop_all",{});win.refresh()}}
        }
    }
    ColumnLayout {
        id:content;anchors.fill:parent;anchors.margins:12;spacing:6;visible:!!win.request
        UiLabel {id:titleLabel;objectName:"AgentPromptTitle";text:(win.request?win.request.agent:"An agent")+" is asking to run this"+(win.waiting>1?" ("+win.waiting+" waiting)":"");font.bold:true;textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true}
        UiLabel {text:"The name is the one the agent's program gives itself.";textFormat:Text.PlainText;Layout.fillWidth:true;color:AppStyle.Theme.color("#c8c8c8");font.pixelSize:AppStyle.Typography.px(11)}
        UiLabel {text:win.request?win.request.tab+" · "+win.request.host:"";textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true;color:AppStyle.Theme.color("#c8c8c8");font.pixelSize:AppStyle.Typography.px(11)}
        AskedText {id:actionBox;Layout.fillWidth:true;text:win.request?win.request.action:""
            tabStop:true
            // Orca reads a field's name and not its text on arrival: where Qt cannot announce
            // (6.4), the command and why are its description. NVDA reads the text itself.
            description:Qt.platform.os==="windows"||win.canAnnounce||!win.request?"":win.request.action+". "+win.request.reason
        }
        UiLabel {text:win.request?win.request.reason:"";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e6d7b0");font.pixelSize:AppStyle.Typography.px(11)}
        UiLabel {visible:!!win.request && win.request.near_block;text:"Approve all does not cover this.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e6d7b0");font.pixelSize:AppStyle.Typography.px(11)}
        UiLabel {text:win.request?"Refused in "+Math.max(1,Math.ceil(win.request.seconds_left/60))+" min if no one answers. Closing this window refuses it.":"";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#c8c8c8");font.pixelSize:AppStyle.Typography.px(11)}
        RowLayout {id:buttonRow;Layout.fillWidth:true;spacing:6
            IconButton {id:denyButton;objectName:"AgentPromptDeny";symbol:"cancel";text:"Deny";focusPolicy:Qt.TabFocus;enabled:win.armed;onClicked:win.answer(false,false)}
            IconButton {id:allowButton;objectName:"AgentPromptAllow";symbol:"accept";text:"Allow once";focusPolicy:Qt.TabFocus;enabled:win.armed;onClicked:win.answer(true,false)}
            Item {Layout.fillWidth:true}
            IconButton {id:allButton;objectName:"AgentPromptAll";symbol:"accept";text:"Approve all from this agent";focusPolicy:Qt.TabFocus;enabled:win.armed && !!win.request && !win.request.near_block
                ToolTip.visible:hovered;ToolTip.text:"Until this agent stops. Blocked commands stay blocked, and what runs is written to the action log.";onClicked:win.answer(true,true)}
        }
    }
}
