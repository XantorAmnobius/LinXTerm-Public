import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Dialogs as NativeDialogs
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Configuration, Security: signing in to LinXTerm itself. A login password of its
// own, an authenticator app's codes, or both; recovery codes; and asking when LinXTerm starts.
// Changing any of it asks first for what is asked now.
ColumnLayout {
    id:security
    objectName:"SecuritySettings"
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    component HelpText: PlainLabel { wrapMode:Text.WordWrap; Layout.fillWidth:true; color:AppStyle.Theme.color("#aaaaaa"); font.pixelSize:AppStyle.Typography.px(11) }
    required property var act
    property var copyText:null
    signal lockRequested()
    property var state:({})
    // The lock and workspace shortcuts, kept with the workspace list.
    property var shortcuts:({})
    function loadShortcuts(){const r=act("workspaces_list",{});if(r.ok && r.value.shortcuts)shortcuts=r.value.shortcuts}
    property string message:""
    property bool failed:false
    spacing:AppStyle.Density.gap
    function refresh(){const r=act("lock_state",{});if(r.ok)state=r.value.state}
    function report(r,done){failed=!r.ok;message=r.ok?done:r.error;if(r.ok){state=r.value.state || state;if(r.value.recovery_codes)showCodes(r.value.recovery_codes)}refresh();return r}
    // What changes how LinXTerm is signed in to goes through here: once something is set up, what
    // it asks now is asked first.
    function guarded(action,payload,done){
        if(!state.configured)return report(act(action,payload),done)
        confirm.pending={action:action,payload:payload,done:done};confirm.show()
        return null
    }
    function showCodes(codes){codesDialog.codes=codes;codesDialog.open()}
    Component.onCompleted:{refresh();loadShortcuts()}
    onVisibleChanged:if(visible){refresh();loadShortcuts()}

    GroupBox {
        title:"Signing in to LinXTerm";Layout.fillWidth:true
        ColumnLayout {
            anchors.fill:parent;spacing:AppStyle.Density.gap
            HelpText {text:"LinXTerm can ask who you are before it shows anything: a login password of its own, separate from the master password that guards saved secrets; a 6-digit code from an authenticator app such as Duo Mobile, Google Authenticator or Microsoft Authenticator; or both. Recovery codes sign in once each when the phone or the password is lost."}
            GridLayout {
                columns:3;columnSpacing:10;rowSpacing:6;Layout.fillWidth:true
                PlainLabel {text:"Login password"}
                PlainLabel {objectName:"SecurityPasswordState";text:security.state.password?"Set":"Not set";Layout.fillWidth:true;color:security.state.password?AppStyle.Theme.color("#8ed49c"):AppStyle.Theme.color("#aaaaaa")}
                RowLayout {
                    IconButton {objectName:"SecuritySetPassword";symbol:"key";text:security.state.password?"Change…":"Set…";onClicked:passwordDialog.show()}
                    IconButton {objectName:"SecurityRemovePassword";symbol:"delete";text:"Remove";enabled:!!security.state.password;onClicked:security.guarded("lock_password_remove",{},"The login password was removed.")}
                }
                PlainLabel {text:"Authenticator app"}
                PlainLabel {objectName:"SecurityAuthenticatorState";text:security.state.authenticator?"Set up":"Not set up";Layout.fillWidth:true;color:security.state.authenticator?AppStyle.Theme.color("#8ed49c"):AppStyle.Theme.color("#aaaaaa")}
                RowLayout {
                    IconButton {objectName:"SecuritySetAuthenticator";symbol:"connect";text:security.state.authenticator?"Set up again…":"Set up…";onClicked:authenticatorDialog.begin()}
                    IconButton {objectName:"SecurityRemoveAuthenticator";symbol:"delete";text:"Remove";enabled:!!security.state.authenticator;onClicked:security.guarded("lock_authenticator_remove",{},"The authenticator was removed.")}
                }
                PlainLabel {text:"Recovery codes"}
                PlainLabel {objectName:"SecurityRecoveryState";text:security.state.configured?(security.state.recovery_left+" left"):"Made when you set up a password or an authenticator";Layout.fillWidth:true;color:AppStyle.Theme.color("#aaaaaa");wrapMode:Text.WordWrap}
                IconButton {objectName:"SecurityNewCodes";symbol:"refresh";text:"New codes…";enabled:!!security.state.configured;onClicked:security.guarded("lock_recovery_new",{},"New recovery codes were made; the old ones no longer work.")}
            }
            UiCheckBox {
                objectName:"SecurityAtStart";text:"Ask when LinXTerm starts";enabled:!!security.state.configured;checked:!!security.state.at_start
                onToggled:{const wanted=checked;checked=Qt.binding(function(){return !!security.state.at_start});security.guarded("lock_options",{at_start:wanted},wanted?"LinXTerm asks for this when it starts.":"LinXTerm no longer asks when it starts.")}
            }
            // Locking while it runs.
            RowLayout {
                Layout.fillWidth:true
                UiCheckBox {
                    id:idleLock;objectName:"SecurityIdleLock";text:"Lock after";enabled:!!security.state.configured;checked:!!security.state.idle_minutes
                    onToggled:{const wanted=checked;checked=Qt.binding(function(){return !!security.state.idle_minutes});security.guarded("lock_options",{idle_minutes:wanted?idleMinutes.value:null},wanted?"LinXTerm locks itself after "+idleMinutes.value+" minutes unused.":"LinXTerm no longer locks itself.")}
                }
                UiSpinBox {id:idleMinutes;objectName:"SecurityIdleMinutes";from:1;to:1440;editable:true;enabled:!!security.state.configured;value:security.state.idle_minutes || 15
                    onValueModified:if(security.state.idle_minutes)security.guarded("lock_options",{idle_minutes:value},"LinXTerm locks itself after "+value+" minutes unused.")}
                PlainLabel {text:"minutes unused";Layout.fillWidth:true;elide:Text.ElideRight}
            }
            RowLayout {
                Layout.fillWidth:true
                IconButton {objectName:"SecurityLockNow";symbol:"key";text:"Lock now";enabled:!!security.state.configured;onClicked:security.lockRequested()
                    ToolTip.visible:hovered;ToolTip.delay:800;ToolTip.text:"Lock LinXTerm now"+(security.shortcuts.lock?" ("+security.shortcuts.lock+")":"")}
                PlainLabel {text:"Lock shortcut"}
                ShortcutField {objectName:"SecurityLockShortcut";Layout.fillWidth:true;sequence:security.shortcuts.lock || ""
                    onChosen:function(sequence){const s=Object.assign({},security.shortcuts,{lock:sequence});const r=security.act("workspaces_shortcuts",s);security.failed=!r.ok;security.message=r.ok?(sequence?"LinXTerm locks with "+sequence+".":"LinXTerm has no lock shortcut now; Lock now and the Terminal menu still lock it."):r.error;security.loadShortcuts()}}
            }
            HelpText {text:"Locked, LinXTerm hides its windows until you sign in again; its connections go on running. The lock shortcut"+(security.shortcuts.lock?" ("+security.shortcuts.lock+")":"")+", or Lock LinXTerm in the Terminal menu, locks it at any time, in every workspace. Click the shortcut and press the keys you want, such as Ctrl+Alt+L."}
            HelpText {objectName:"SecurityMessage";visible:security.message.length>0;text:security.message;color:security.failed?AppStyle.Theme.color("#f08a7a"):AppStyle.Theme.color("#8ed49c")}
            HelpText {text:"This guards LinXTerm's window. It does not encrypt files: someone who can change this account's files can remove the sign-in, which is kept in app-lock.json in LinXTerm's data folder. The password is kept only as a hash."}
        }
    }

    // What is asked now, before a change.
    UiDialog {
        id:confirm;objectName:"SecurityConfirm";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:420;title:"Confirm it is you";standardButtons:Dialog.NoButton
        property var pending:null
        function show(){currentPassword.clear();currentCode.clear();open();(security.state.password?currentPassword:currentCode).forceActiveFocus()}
        function go(){
            const p=pending,given={current_password:currentPassword.text,current_code:currentCode.text};close()
            if(p)security.report(security.act(p.action,Object.assign({},p.payload,given)),p.done)
        }
        // What waits may hold a new password: it is not kept once the question is gone.
        onClosed:{pending=null;currentPassword.clear();currentCode.clear()}
        contentItem:ColumnLayout {
            spacing:8
            PlainLabel {text:"Give what LinXTerm asks for now to change how it is signed in to.";wrapMode:Text.WordWrap;Layout.fillWidth:true}
            UiTextField {id:currentPassword;objectName:"SecurityCurrentPassword";visible:!!security.state.password;Layout.fillWidth:true;echoMode:TextInput.Password;placeholderText:"Current login password";onAccepted:security.state.authenticator?currentCode.forceActiveFocus():confirm.go()}
            UiTextField {id:currentCode;objectName:"SecurityCurrentCode";visible:!!security.state.authenticator;Layout.fillWidth:true;placeholderText:"Code the authenticator app shows now";maximumLength:8;onAccepted:confirm.go()}
            RowLayout {Layout.alignment:Qt.AlignRight
                IconButton {symbol:"cancel";text:"Cancel";onClicked:confirm.close()}
                IconButton {objectName:"SecurityConfirmGo";symbol:"accept";text:"Continue";onClicked:confirm.go()}}
        }
    }

    // A new login password, typed twice.
    UiDialog {
        id:passwordDialog;objectName:"SecurityPasswordDialog";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:420;title:"Login password for LinXTerm";standardButtons:Dialog.NoButton
        property string problem:""
        function show(){newPassword.clear();repeatPassword.clear();problem="";open();newPassword.forceActiveFocus()}
        function save(){
            if(newPassword.text.length<8){problem="Use at least 8 characters.";return}
            if(newPassword.text!==repeatPassword.text){problem="The two passwords differ.";return}
            const password=newPassword.text;newPassword.clear();repeatPassword.clear();close()
            security.guarded("lock_password_set",{password:password},"The login password was set.")
        }
        contentItem:ColumnLayout {
            spacing:8
            PlainLabel {text:"A password for LinXTerm alone. It is not the master password, and it is kept only as a hash.";wrapMode:Text.WordWrap;Layout.fillWidth:true}
            UiTextField {id:newPassword;objectName:"SecurityNewPassword";Layout.fillWidth:true;echoMode:TextInput.Password;placeholderText:"New login password";maximumLength:256;onAccepted:repeatPassword.forceActiveFocus()}
            UiTextField {id:repeatPassword;objectName:"SecurityRepeatPassword";Layout.fillWidth:true;echoMode:TextInput.Password;placeholderText:"The same again";maximumLength:256;onAccepted:passwordDialog.save()}
            PlainLabel {visible:passwordDialog.problem.length>0;text:passwordDialog.problem;color:AppStyle.Theme.color("#e4b16b")}
            RowLayout {Layout.alignment:Qt.AlignRight
                IconButton {symbol:"cancel";text:"Cancel";onClicked:passwordDialog.close()}
                IconButton {objectName:"SecuritySavePassword";symbol:"accept";text:"Save";onClicked:passwordDialog.save()}}
        }
    }

    // A new authenticator: its QR code to scan, and a code from it to show it took.
    UiDialog {
        id:authenticatorDialog;objectName:"SecurityAuthenticatorDialog";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:480;title:"Set up an authenticator app";standardButtons:Dialog.NoButton
        property var setup:({})
        property string problem:""
        function begin(){
            const r=security.act("lock_authenticator_begin",{})
            if(!r.ok){security.report(r,"");return}
            setup=r.value;problem="";firstCode.clear();open();firstCode.forceActiveFocus()
        }
        function finish(){
            const code=firstCode.text.replace(/\s/g,"")
            if(!/^[0-9]{6}$/.test(code)){problem="Enter the 6 digits the app shows.";return}
            close()
            security.guarded("lock_authenticator_confirm",{code:code},"The authenticator was set up. LinXTerm asks for its code from now on.")
            setup={}
        }
        contentItem:ColumnLayout {
            spacing:8
            PlainLabel {text:"Scan this with Duo Mobile, Google Authenticator, Microsoft Authenticator or another authenticator app, then enter the code it shows.";wrapMode:Text.WordWrap;Layout.fillWidth:true}
            Rectangle {
                Layout.alignment:Qt.AlignHCenter;width:220;height:220;color:"white";radius:4
                Image {objectName:"SecurityQr";anchors.fill:parent;anchors.margins:4;fillMode:Image.PreserveAspectFit;smooth:false;cache:false
                    source:authenticatorDialog.setup.qr_svg?"data:image/svg+xml,"+encodeURIComponent(authenticatorDialog.setup.qr_svg):""
                    sourceSize:Qt.size(424,424)}
            }
            PlainLabel {text:"Or type this key into the app: "+(authenticatorDialog.setup.secret || "").replace(/(.{4})/g,"$1 ").trim();wrapMode:Text.WrapAnywhere;Layout.fillWidth:true;font.family:"monospace";color:AppStyle.Theme.color("#c9d1d9")}
            UiTextField {id:firstCode;objectName:"SecurityFirstCode";Layout.fillWidth:true;placeholderText:"6-digit code from the app";maximumLength:8;onAccepted:authenticatorDialog.finish()}
            PlainLabel {visible:authenticatorDialog.problem.length>0;text:authenticatorDialog.problem;color:AppStyle.Theme.color("#e4b16b")}
            RowLayout {Layout.alignment:Qt.AlignRight
                IconButton {symbol:"cancel";text:"Cancel";onClicked:{authenticatorDialog.close();authenticatorDialog.setup={}}}
                IconButton {objectName:"SecurityFinishAuthenticator";symbol:"accept";text:"Set up";onClicked:authenticatorDialog.finish()}}
        }
    }

    // Recovery codes, shown once.
    UiDialog {
        id:codesDialog;objectName:"SecurityCodesDialog";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:420;title:"Recovery codes";standardButtons:Dialog.NoButton;closePolicy:Popup.NoAutoClose
        property var codes:[]
        readonly property string text:codes.join("\n")
        contentItem:ColumnLayout {
            spacing:8
            PlainLabel {text:"Keep these somewhere safe, away from this computer. Each signs in to LinXTerm once, in place of the password and the code. They are shown only now.";wrapMode:Text.WordWrap;Layout.fillWidth:true}
            TextArea {id:codesText;objectName:"SecurityCodes";text:codesDialog.text;readOnly:true;selectByMouse:true;font.family:"monospace";font.pixelSize:AppStyle.Typography.px(14);Layout.fillWidth:true;Layout.preferredHeight:implicitHeight;color:AppStyle.Theme.color("#e2e6e9")
                background:Rectangle {color:AppStyle.Theme.color("#151515");border.color:AppStyle.Theme.color("#3a3a3a");radius:3}}
            RowLayout {Layout.fillWidth:true
                IconButton {symbol:"copy";text:"Copy";onClicked:{if(security.copyText)security.copyText(codesText.text);else{codesText.selectAll();codesText.copy();codesText.deselect()};security.message="The recovery codes were copied."}}
                IconButton {symbol:"save";text:"Save to a file…";onClicked:codesFile.open()}
                Item {Layout.fillWidth:true}
                IconButton {objectName:"SecurityCodesDone";symbol:"accept";text:"I have kept them";onClicked:{codesDialog.close();codesDialog.codes=[]}}}
        }
    }
    UiFileDialog {id:codesFile;title:"Save the recovery codes";fileMode:NativeDialogs.FileDialog.SaveFile;defaultSuffix:"txt";nameFilters:["Text files (*.txt)"]
        onAccepted:{const r=security.act("save_text",{path:toPath(selectedFile),text:"LinXTerm recovery codes\n\n"+codesDialog.text+"\n"});security.failed=!r.ok;security.message=r.ok?"The recovery codes were saved.":r.error}}
}
