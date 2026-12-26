import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Window
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Signing in to LinXTerm: before anything is shown when it starts, and to unlock
// it. It asks for what Configuration, Security set up: the login password, a code
// from the authenticator app, or both; or one recovery code instead. Nothing behind it is shown,
// and agents are answered by nothing, until it is right.
ApplicationWindow {
    id:lock
    objectName:"LinXTermSignIn"
    property var manager
    property var state:({})
    // A damaged settings file: said, with what to do, and nothing signs in.
    property string problem:""
    // "start" when LinXTerm starts; "locked" when it was locked while running.
    property string reason:"start"
    property string message:""
    property bool recovering:false
    property int waitLeft:state.wait_seconds || 0
    signal unlocked()
    width:460;height:Math.min(560,Screen.desktopAvailableHeight-80);minimumWidth:400;minimumHeight:380
    visibility:Window.Windowed
    title:reason==="locked"?"LinXTerm is locked":"Sign in to LinXTerm"
    color:AppStyle.Theme.color("#1b1d20")
    palette.window:AppStyle.Theme.window;palette.windowText:AppStyle.Theme.windowText;palette.base:AppStyle.Theme.base;palette.text:AppStyle.Theme.windowText;palette.button:AppStyle.Theme.button;palette.buttonText:AppStyle.Theme.windowText;palette.highlight:AppStyle.Theme.highlight;palette.highlightedText:AppStyle.Theme.highlightedText
    palette.placeholderText:AppStyle.Theme.color("#8a9198")
    function call(name,args){return JSON.parse(manager.action(name,JSON.stringify(args||{})))}
    function refresh(){const r=call("lock_state",{});if(r.ok)state=r.value.state}
    function signIn(){
        if(problem.length)return false
        const r=call("lock_unlock",{password:passwordField.text,code:codeField.text,recovery:recoveryField.text})
        passwordField.clear();codeField.clear();recoveryField.clear()
        if(r.ok){message="";unlocked();return true}
        message=r.error;refresh()
        if(state.password)passwordField.forceActiveFocus();else codeField.forceActiveFocus()
        return false
    }
    Timer {interval:1000;repeat:true;running:lock.visible && lock.waitLeft>0;onTriggered:{lock.waitLeft--;if(lock.waitLeft<=0)lock.message=""}}
    Component.onCompleted:{show();raise();requestActivate();if(state.password)passwordField.forceActiveFocus();else codeField.forceActiveFocus()}
    // Closing it at the start quits, as nothing else is open yet.
    onClosing:function(close){if(reason==="start")Qt.quit();else close.accepted=false}
    ColumnLayout {
        anchors.centerIn:parent;width:Math.min(380,parent.width-40);spacing:10
        Image {source:"qrc:/linxterm/linxterm.svg";sourceSize:Qt.size(128,128);Layout.preferredWidth:64;Layout.preferredHeight:64;Layout.alignment:Qt.AlignHCenter}
        UiLabel {text:lock.title;font.pixelSize:AppStyle.Typography.px(17);font.bold:true;Layout.alignment:Qt.AlignHCenter;textFormat:Text.PlainText}
        UiLabel {visible:lock.problem.length>0;text:lock.problem;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#f08a7a");textFormat:Text.PlainText}
        UiLabel {
            visible:!lock.problem.length;Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#aab4bd");horizontalAlignment:Text.AlignHCenter
            text:lock.recovering?"Enter one of your recovery codes. Each signs in once.":lock.state.password && lock.state.authenticator?"Enter your login password and the code your authenticator app shows.":lock.state.password?"Enter your login password.":"Enter the code your authenticator app shows."
        }
        UiTextField {id:passwordField;objectName:"SignInPassword";visible:!lock.recovering && !!lock.state.password && !lock.problem.length;Layout.fillWidth:true;echoMode:TextInput.Password;placeholderText:"Login password";maximumLength:256;onAccepted:lock.state.authenticator?codeField.forceActiveFocus():lock.signIn()}
        UiTextField {id:codeField;objectName:"SignInCode";visible:!lock.recovering && !!lock.state.authenticator && !lock.problem.length;Layout.fillWidth:true;placeholderText:"6-digit code";maximumLength:8;inputMethodHints:Qt.ImhDigitsOnly;onAccepted:lock.signIn()
            validator:RegularExpressionValidator{regularExpression:/[0-9 ]{0,8}/}}
        UiTextField {id:recoveryField;objectName:"SignInRecovery";visible:lock.recovering && !lock.problem.length;Layout.fillWidth:true;placeholderText:"Recovery code, as xxxx-xxxx";maximumLength:20;onAccepted:lock.signIn()}
        UiLabel {objectName:"SignInMessage";visible:text.length>0;text:lock.waitLeft>0?"Too many wrong tries. Try again in "+lock.waitLeft+" seconds.":lock.message;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b");textFormat:Text.PlainText}
        RowLayout {
            Layout.fillWidth:true
            UiButton {id:recoveryToggle;objectName:"SignInRecoveryToggle";visible:!lock.problem.length && (lock.state.recovery_left || 0)>0;flat:true;text:lock.recovering?"Back":"Use a recovery code";onClicked:{lock.recovering=!lock.recovering;lock.message="";(lock.recovering?recoveryField:(lock.state.password?passwordField:codeField)).forceActiveFocus()}}
            Item {Layout.fillWidth:true}
            IconButton {id:quitButton;visible:lock.reason==="start";symbol:"exit";text:"Quit";onClicked:Qt.quit()}
            IconButton {id:signInButton;objectName:"SignInButton";symbol:"accept";text:lock.reason==="locked"?"Unlock":"Sign in";enabled:!lock.problem.length && lock.waitLeft<=0;onClicked:lock.signIn()}
        }
    }
}
