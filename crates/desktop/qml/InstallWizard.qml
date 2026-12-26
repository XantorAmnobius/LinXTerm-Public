import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Window
import QtQuick.Dialogs as NativeDialogs
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// What a setup program opens: where to install, what to add, then installing and what to do next.
ApplicationWindow {
    id:wizard
    objectName:"LinXTermMainWindow"
    property var manager
    property var plan:({})
    property string page:"choose"
    property string error:""
    property var outcome:null
    width:640;height:480;minimumWidth:520;minimumHeight:420
    visibility:Window.Windowed
    title:"Install LinXTerm"
    color:AppStyle.Theme.color("#202020")
    // The whole palette, from LinXTerm's theme, so that no colour comes from the system theme.
    palette.window:AppStyle.Theme.window;palette.windowText:AppStyle.Theme.windowText;palette.base:AppStyle.Theme.base;palette.alternateBase:AppStyle.Theme.alternateBase;palette.text:AppStyle.Theme.windowText;palette.button:AppStyle.Theme.button;palette.buttonText:AppStyle.Theme.windowText;palette.brightText:AppStyle.Theme.brightText;palette.highlight:AppStyle.Theme.highlight;palette.highlightedText:AppStyle.Theme.highlightedText;palette.light:AppStyle.Theme.rowHighlight;palette.midlight:AppStyle.Theme.rowPressed;palette.mid:AppStyle.Theme.mid;palette.dark:AppStyle.Theme.edge;palette.shadow:AppStyle.Theme.shadow;palette.placeholderText:AppStyle.Theme.placeholderText;palette.toolTipBase:AppStyle.Theme.toolTipBase;palette.toolTipText:AppStyle.Theme.windowText;palette.link:AppStyle.Theme.link;palette.linkVisited:AppStyle.Theme.linkVisited
    palette.disabled.text:AppStyle.Theme.disabledText;palette.disabled.windowText:AppStyle.Theme.disabledText;palette.disabled.buttonText:AppStyle.Theme.disabledText;palette.disabled.placeholderText:AppStyle.Theme.disabledText
    function call(name,args){return JSON.parse(manager.action(name,JSON.stringify(args||{})))}
    function load(){const r=call("installer_plan");if(!r.ok){error=r.error;page="failed";return}plan=r.value;rootField.text=plan.root}
    // For me only, or for everyone on the computer, each with its own usual folder.
    property bool machine:false
    function chooseScope(everyone){
        const usual=machine?wizard.plan.machine_root:wizard.plan.root
        machine=everyone
        if(!rootField.text.length || rootField.text===usual)rootField.text=everyone?wizard.plan.machine_root:wizard.plan.root
    }
    // LinXTerm goes in a folder of its own inside the one chosen, unless that is one already.
    function chosenFolder(path){
        if(/[\\\/]LinXTerm$/i.test(path))return path
        return path.replace(/[\\\/]+$/,"")+(wizard.plan.windows?"\\":"/")+"LinXTerm"
    }
    function start(){
        const r=call("installer_start",{root:rootField.text,menu:menuOption.checked,desktop:desktopOption.checked,register:registerOption.checked,machine:wizard.machine})
        if(!r.ok){error=r.error;return}
        error="";page="working"
    }
    function poll(){
        if(page!=="working")return
        const r=call("installer_poll");if(!r.ok)return
        if(r.value.running||!r.value.result)return
        if(r.value.result.ok){outcome=r.value.result.value;page="done"}else{error=r.value.result.error;page="failed"}
    }
    function finish(){
        if(openOption.checked||agentOption.checked){const r=call("installer_launch",{agent_setup:agentOption.checked});if(!r.ok){error=r.error;return}}
        Qt.quit()
    }
    UiFolderDialog {
        id:folderChooser;title:"Install LinXTerm in"
        onAccepted:rootField.text=wizard.chosenFolder(wizard.manager.local_file_path(selectedFolder.toString()))
    }
    // The window is given its manager after it is made, so it starts from there.
    onManagerChanged:if(manager)load()
    Timer {interval:200;repeat:true;running:wizard.page==="working";onTriggered:wizard.poll()}
    ColumnLayout {
        anchors.fill:parent;anchors.margins:18;spacing:AppStyle.Density.gap+2
        RowLayout {spacing:12
            Image {source:"qrc:/linxterm/linxterm.svg";sourceSize.width:44;sourceSize.height:44;Layout.preferredWidth:44;Layout.preferredHeight:44}
            ColumnLayout {spacing:2
                UiLabel {objectName:"WizardTitle";text:wizard.page==="done"?"LinXTerm is installed":wizard.page==="failed"?"LinXTerm could not be installed":"Install LinXTerm "+(wizard.plan.version||"");font.bold:true;font.pixelSize:AppStyle.Typography.px(16)}
                UiLabel {text:"Terminals, remote sessions, desktops, files and a browser";color:AppStyle.Theme.color("#a8a8a8");font.pixelSize:AppStyle.Typography.px(11)}
            }
        }
        ColumnLayout {visible:wizard.page==="choose";Layout.fillWidth:true;Layout.fillHeight:true;spacing:AppStyle.Density.gap
            UiLabel {objectName:"WizardScopeText";text:wizard.machine?"Installs for everyone who signs in to this computer, in Program Files. Windows asks for administrator rights when you choose Install. Each person's sessions and settings stay their own.":"Installs for you only, with no administrator rights needed. Your sessions and settings are kept in their own place, and are not changed.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true}
            UiLabel {visible:!!wizard.plan.installed;text:"Version "+wizard.plan.installed+" is installed there. This adds "+wizard.plan.version+" beside it, and the earlier one stays for going back.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e6d7b0")}
            RowLayout {
                visible:wizard.plan.windows===true && !!wizard.plan.machine_root;spacing:14
                UiRadioButton {objectName:"WizardForMe";text:"Just for me";checked:!wizard.machine;onClicked:wizard.chooseScope(false)}
                UiRadioButton {objectName:"WizardForEveryone";text:"Everyone on this computer";checked:wizard.machine;onClicked:wizard.chooseScope(true)}
            }
            UiLabel {text:"Install in";font.bold:true}
            RowLayout {
                Layout.fillWidth:true
                UiTextField {id:rootField;objectName:"WizardRoot";Layout.fillWidth:true;selectByMouse:true}
                IconButton {objectName:"WizardChooseFolder";symbol:"folder";text:"Choose…";onClicked:folderChooser.open()}
            }
            UiCheckBox {id:menuOption;objectName:"WizardMenu";checked:true;text:wizard.plan.windows?"Add LinXTerm to the Start menu":"Add LinXTerm to the applications menu"}
            UiCheckBox {id:desktopOption;objectName:"WizardDesktop";text:"Add a shortcut to the desktop"}
            UiCheckBox {id:registerOption;objectName:"WizardRegister";visible:wizard.plan.windows===true;checked:wizard.plan.windows===true;text:"List LinXTerm in Settings, Apps, to uninstall it from there"}
            Item {Layout.fillHeight:true}
        }
        ColumnLayout {visible:wizard.page==="working";Layout.fillWidth:true;Layout.fillHeight:true
            Item {Layout.fillHeight:true}
            UiLabel {text:wizard.machine && !wizard.plan.elevated?"Installing for everyone: answer Windows' question to allow it…":"Installing…";Layout.alignment:Qt.AlignHCenter}
            UiProgressBar {indeterminate:true;Layout.fillWidth:true}
            Item {Layout.fillHeight:true}
        }
        ColumnLayout {visible:wizard.page==="done";Layout.fillWidth:true;Layout.fillHeight:true;spacing:AppStyle.Density.gap
            UiLabel {text:wizard.outcome?"Installed in "+wizard.outcome.installed.root+".":"";textFormat:Text.PlainText;wrapMode:Text.WrapAnywhere;Layout.fillWidth:true}
            UiLabel {visible:!!wizard.outcome && !!wizard.outcome.installed.previous;text:wizard.outcome && wizard.outcome.installed.previous?"Version "+wizard.outcome.installed.previous+" is still there to go back to.":"";textFormat:Text.PlainText;Layout.fillWidth:true;color:AppStyle.Theme.color("#a8a8a8")}
            UiCheckBox {id:openOption;objectName:"WizardOpen";checked:true;text:"Open LinXTerm now"}
            UiCheckBox {id:agentOption;objectName:"WizardAgents";text:"Set up AI apps to use LinXTerm, such as Claude, Cursor or Codex"}
            UiLabel {text:"You can do that later too, from Agent Access, then Set up AI apps.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#a8a8a8");font.pixelSize:AppStyle.Typography.px(11)}
            Item {Layout.fillHeight:true}
        }
        ColumnLayout {visible:wizard.page==="failed";Layout.fillWidth:true;Layout.fillHeight:true
            UiLabel {objectName:"WizardError";text:wizard.error;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b")}
            UiLabel {text:"Nothing that was already installed has been changed.";textFormat:Text.PlainText;Layout.fillWidth:true}
            Item {Layout.fillHeight:true}
        }
        UiLabel {visible:wizard.page==="choose" && wizard.error.length>0;text:wizard.error;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b")}
        RowLayout {Layout.fillWidth:true
            Item {Layout.fillWidth:true}
            IconButton {objectName:"WizardCancel";visible:wizard.page==="choose";symbol:"cancel";text:"Cancel";onClicked:Qt.quit()}
            IconButton {objectName:"WizardInstall";visible:wizard.page==="choose";symbol:"accept";text:"Install";onClicked:wizard.start()}
            IconButton {objectName:"WizardFinish";visible:wizard.page==="done";symbol:"accept";text:"Finish";onClicked:wizard.finish()}
            IconButton {objectName:"WizardClose";visible:wizard.page==="failed";symbol:"cancel";text:"Close";onClicked:Qt.quit()}
        }
    }
}
