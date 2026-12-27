import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import LinXTerm.Style 1.0 as AppStyle
UiDialog {
    id:dialog
    property var manager
    property string activeId:""
    property string activeName:""
    property var state:({grants:[]})
    property string error:""
    signal copyRequested(string text)
    signal rulesRequested()
    signal setupRequested()
    signal guideRequested()
    signal riskRequested()
    modal:true;anchors.centerIn:parent;width:Math.min(900,parent.width-40);height:Math.min(680,parent.height-40)
    title:"Global agent access";standardButtons:Dialog.Close
    function call(command,args){const r=JSON.parse(manager.agent_action(command,JSON.stringify(args || {})));if(r.ok){state=r.value;error=""}else error=r.error;return r}
    // Asked twice a second: it leaves the last problem said, which a call of the person's own clears.
    function refresh(){const r=JSON.parse(manager.agent_action("status","{}"));if(r.ok)state=r.value;else error=r.error}
    function grant(input){return call("grant",{id:activeId,input:input})}
    function policy(enabled,input){return call("policy",{enabled:enabled,input:input})}
    function mcpArguments(){return ["mcp","--attach-gui",state.endpoint_path,"--allow-gui-input"]}
    onOpened:{error="";refresh()}
    Timer {interval:500;repeat:true;running:dialog.visible;onTriggered:dialog.refresh()}
    // The whole page scrolls when it is taller than the window, at a large interface font.
    contentItem:ScrollView {id:page;clip:true;contentWidth:availableWidth
      ColumnLayout {width:page.availableWidth;spacing:AppStyle.Density.gap
        UiCheckBox {text:"Enable global agent access on every launch";wrap:true;Layout.fillWidth:true;checked:dialog.state.global_enabled===true;onToggled:dialog.policy(checked,dialog.state.global_input===true)}
        UiCheckBox {text:"Allow terminal and RDP input globally";wrap:true;Layout.fillWidth:true;enabled:dialog.state.global_enabled===true;checked:dialog.state.global_input===true;onToggled:dialog.policy(dialog.state.global_enabled===true,checked)}
        UiLabel {text:"Applies to existing and future local/SSH tabs in this workspace, including reconnects and detached windows. Reads include monitoring snapshots, screenshots of connected, visible RDP tabs, and the files of connected file panels. Input, which also lets agents change those files, requires the MCP client's --allow-gui-input flag too. Sign-in and macro protections remain in effect.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11)}
        UiLabel {text:dialog.state.scope || "";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#aaaaaa");font.pixelSize:AppStyle.Typography.px(11)}
        UiLabel {text:dialog.state.listening ? "Global access: "+(dialog.state.global_input?"read and input":"read only")+" · "+(dialog.state.grants || []).length+" terminal(s) · "+(dialog.state.desktop_count || 0)+" RDP tab(s)" : dialog.state.global_enabled ? "Global access is enabled; the bridge is unavailable." : "Global access is off.";font.bold:true;textFormat:Text.PlainText;Layout.fillWidth:true;wrapMode:Text.WordWrap}
        ColumnLayout {Layout.fillWidth:true
                Repeater {model:dialog.state.grants || []
                    UiLabel {required property var modelData;text:modelData.name+" · "+(modelData.input_allowed?"Read and input":"Read only");textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true}
                }
        }
        UiLabel {text:"MCP executable command";font.bold:true}
        UiTextField {text:dialog.state.command || "";readOnly:true;selectByMouse:true;Layout.fillWidth:true}
        UiLabel {objectName:"AgentCommandProblem";visible:text.length>0;text:dialog.state.command_problem || "";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b");font.pixelSize:AppStyle.Typography.px(11)}
        UiLabel {text:"Arguments (JSON array; enter each item as a separate argument)";font.bold:true}
        UiTextField {text:dialog.state.endpoint_path ? JSON.stringify(dialog.mcpArguments()) : "";readOnly:true;selectByMouse:true;Layout.fillWidth:true}
        UiLabel {text:(manager.from_store?"The command and its file stay the same through restarts and updates.":"Install LinXTerm before copying this: the command and its file then stay the same through restarts and updates.")+" LinXTerm changes the settings of an AI app only when you press its button under Set up AI apps.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#aaaaaa");font.pixelSize:AppStyle.Typography.px(11)}
        // The buttons go onto another line when they do not fit, at any interface font size.
        Flow {
            Layout.fillWidth:true;spacing:AppStyle.Density.gap
            IconButton {symbol:"copy";text:"Copy command";enabled:!!dialog.state.command;onClicked:dialog.copyRequested(dialog.state.command || "")}
            IconButton {symbol:"copy";text:"Copy MCP arguments";onClicked:dialog.copyRequested(JSON.stringify(dialog.mcpArguments()))}
        }
        Flow {
            objectName:"AgentAccessButtons";Layout.fillWidth:true;spacing:AppStyle.Density.gap
            IconButton {symbol:"download";text:"Set up AI apps…";onClicked:dialog.setupRequested()}
            IconButton {symbol:"settings";text:"Approval rules…";onClicked:dialog.rulesRequested()}
            IconButton {objectName:"AgentGuideButton";symbol:"edit";text:"Agent guide…";onClicked:dialog.guideRequested()}
            IconButton {objectName:"RiskSettingsButton";symbol:"settings";text:"Risk presets and reviewer…";onClicked:dialog.riskRequested()}
            IconButton {symbol:"stop";text:"Disable all agent access";enabled:dialog.state.global_enabled===true || dialog.state.listening===true;onClicked:dialog.policy(false,dialog.state.global_input===true)}
            IconButton {symbol:"reconnect";text:"Reset profile identity…";onClicked:resetConfirm.open()}
        }
        UiLabel {text:dialog.error || dialog.state.error || dialog.state.last_action || "";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b");font.pixelSize:AppStyle.Typography.px(11)}
      }
    }
    UiDialog {id:resetConfirm;modal:true;anchors.centerIn:parent;title:"Reset agent identity?";standardButtons:Dialog.Yes|Dialog.No
        UiLabel {text:"Rotate this profile identity and the running access credential. Pending agent requests are discarded. The endpoint path, saved policy and open connections stay available.";width:420;wrapMode:Text.WordWrap;textFormat:Text.PlainText}
        onAccepted:dialog.call("reset",{enabled:dialog.state.global_enabled===true,input:dialog.state.global_input===true})
    }
}
