import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// What agents may do without asking.
UiDialog {
    id:dialog
    property var manager
    property var policy:({version:1,mode:"listed",rules:[],log_days:30,log_everything:false,block_desktop_input:false,ask_without_window:true})
    property var rules:[]
    property string message:""
    property string tryResult:""
    property string logFolder:""
    property var logEntries:[]
    modal:true;anchors.centerIn:parent;width:Math.min(820,parent.width-40);height:Math.min(700,parent.height-40);title:"Agent approval rules";standardButtons:Dialog.NoButton
    function call(command,args){return JSON.parse(manager.agent_action(command,JSON.stringify(args||{})))}
    function load(){
        const r=call("policy_read",{})
        if(!r.ok){message=r.error;return}
        use(r.value.policy);message=r.value.error||""
        const s=call("approvals",{});if(s.ok)logFolder=s.value.log_folder||""
    }
    function use(value){policy=value;rules=value.rules.map(rule=>({action:rule.action,command:rule.command,paths:(rule.paths||[]).join(", "),hosts:(rule.hosts||[]).join(", ")}));strictMode.checked=value.mode==="strict";listedMode.checked=value.mode!=="strict";logDays.value=value.log_days;logAll.checked=value.log_everything===true;blockDesktop.checked=value.block_desktop_input===true;askAlone.checked=value.ask_without_window!==false}
    function current(){return {version:1,mode:strictMode.checked?"strict":"listed",log_days:logDays.value,log_everything:logAll.checked,block_desktop_input:blockDesktop.checked,ask_without_window:askAlone.checked,
        rules:rules.map(rule=>({action:rule.action,command:rule.command,paths:rule.paths.split(",").map(p=>p.trim()).filter(p=>p.length),hosts:(rule.hosts||"").split(",").map(h=>h.trim()).filter(h=>h.length)}))}}
    function save(){const r=call("policy_save",{policy:current()});message=r.ok?"Saved.":r.error;return r.ok}
    function tryLine(line){
        const r=call("policy_try",{policy:current(),line:line,host:tryHost.text})
        if(!r.ok){tryResult=r.error;return}
        const v=r.value;tryResult=({allow:"Runs",ask:"Asks",block:"Blocked"})[v.verdict]+": "+v.reason+" Under Approve All Future Requests: "+({allow:"runs and is logged",ask:"still asks",block:"still blocked"})[v.under_approve_all]+"."
    }
    function change(index,field,value){const next=rules.slice();next[index]=Object.assign({},next[index]);next[index][field]=value;rules=next}
    function add(){rules=rules.concat([{action:"ask",command:"",paths:"",hosts:""}]);ruleList.positionViewAtEnd()}
    function showLog(){const r=call("action_log",{limit:200});logEntries=r.ok?r.value.entries:[];message=r.ok?"":r.error;logDialog.open()}
    function when(seconds){return new Date(seconds*1000).toLocaleString(Qt.locale(),Locale.ShortFormat)}
    function remove(index){const next=rules.slice();next.splice(index,1);rules=next}
    onOpened:load()
    // The whole page scrolls when it is taller than the window, at a large interface font.
    contentItem:ScrollView {id:page;clip:true;contentWidth:availableWidth
      ColumnLayout {width:page.availableWidth;spacing:AppStyle.Density.gap
        UiLabel {text:"This reads what agents type, not what a shell ends up doing, so it catches mistakes and is not a wall: a script or an alias shows nothing here. Only rules ask: with none, nothing asks and everything is logged. A line it cannot follow asks only when an Ask or Block rule could be hidden in it. For a hard limit, restrict the account on the server.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e6d7b0");font.pixelSize:AppStyle.Typography.px(11)}
        Flow {
            id:modes;Layout.fillWidth:true;spacing:12
            UiRadioButton {id:listedMode;text:"Ask or block what is listed";checked:true;wrap:true;width:Math.min(implicitWidth,modes.width)}
            UiRadioButton {id:strictMode;objectName:"ApprovalStrict";text:"Ask for everything not allowed, and before writing to system files";wrap:true;width:Math.min(implicitWidth,modes.width)}
        }
        RowLayout {Layout.fillWidth:true
            UiLabel {text:"Action";Layout.preferredWidth:90;font.bold:true}
            UiLabel {text:"Command and its options";Layout.preferredWidth:200;font.bold:true}
            UiLabel {text:"Only in these places (optional)";Layout.fillWidth:true;font.bold:true}
            UiLabel {text:"Only on these hosts (optional)";Layout.preferredWidth:170;font.bold:true}
            Item {implicitWidth:AppStyle.Density.height}
        }
        ListView {id:ruleList;objectName:"ApprovalRuleList";Layout.fillWidth:true;Layout.preferredHeight:Math.max(120,Math.min(contentHeight+4,320));clip:true;model:dialog.rules;spacing:2;boundsBehavior:Flickable.StopAtBounds
            ScrollBar.vertical:ScrollBar {}
            delegate:RowLayout {
                required property var modelData
                required property int index
                width:ruleList.width-14
                UiComboBox {Layout.preferredWidth:90;model:["allow","ask","block"];currentIndex:model.indexOf(modelData.action);onActivated:dialog.change(index,"action",currentText)}
                UiTextField {Layout.preferredWidth:200;text:modelData.command;placeholderText:"rm -rf";onEditingFinished:if(text!==modelData.command)dialog.change(index,"command",text)}
                UiTextField {Layout.fillWidth:true;text:modelData.paths;placeholderText:"Everywhere, or /home/me/scratch/*";onEditingFinished:if(text!==modelData.paths)dialog.change(index,"paths",text)}
                UiTextField {Layout.preferredWidth:170;text:modelData.hosts;placeholderText:"Every host, or *.prod.example";onEditingFinished:if(text!==modelData.hosts)dialog.change(index,"hosts",text)}
                IconButton {symbol:"close";display:AbstractButton.IconOnly;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;ToolTip.visible:hovered;ToolTip.text:"Remove this rule";onClicked:dialog.remove(index)}
            }
        }
        UiLabel {text:"Agents opening a connection are the command connect, or connect ssh, connect sftp, connect ftp, connect vnc and the like; starting a tunnel is tunnel, or tunnel local, tunnel remote or tunnel dynamic. An agent's SQL on a Database tab is sql, or sql delete, sql drop and the like for the statements that start with that word. These take hosts, not places.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#aaaaaa");font.pixelSize:AppStyle.Typography.px(11)}
        RowLayout {
            IconButton {symbol:"add";text:"Add a rule";onClicked:dialog.add()}
            IconButton {symbol:"reconnect";text:"Suggested rules";onClicked:{const r=dialog.call("policy_defaults",{});if(r.ok)dialog.use(r.value.policy)}}
            Item {Layout.fillWidth:true}
        }
        RowLayout {Layout.fillWidth:true
            UiLabel {text:"Try a command"}
            UiTextField {id:tryField;objectName:"ApprovalTry";Layout.fillWidth:true;placeholderText:"rm -rf /home/me/scratch/old, connect ssh, or sql delete";onAccepted:dialog.tryLine(text)}
            UiLabel {text:"on host"}
            UiTextField {id:tryHost;objectName:"ApprovalTryHost";Layout.preferredWidth:150;placeholderText:"any";onAccepted:dialog.tryLine(tryField.text)}
            IconButton {symbol:"find";text:"Try";onClicked:dialog.tryLine(tryField.text)}
        }
        UiLabel {objectName:"ApprovalTryResult";visible:text.length>0;text:dialog.tryResult;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11)}
        UiCheckBox {id:blockDesktop;text:"Block agents' mouse and keyboard on RDP and VNC, where no command can be read";font.pixelSize:AppStyle.Typography.px(11);wrap:true;Layout.fillWidth:true}
        UiCheckBox {id:askAlone;objectName:"ApprovalAskAlone";checked:true;text:"Agents not attached to this window ask in a small LinXTerm window (off: what would ask is refused)";font.pixelSize:AppStyle.Typography.px(11);wrap:true;Layout.fillWidth:true}
        RowLayout {
            Layout.fillWidth:true
            UiLabel {text:"Keep the action log for"}
            UiSpinBox {id:logDays;from:1;to:3650;value:30}
            UiLabel {text:"days"}
            UiCheckBox {id:logAll;text:"Log every agent action, not only those under Approve All";font.pixelSize:AppStyle.Typography.px(11);wrap:true;Layout.fillWidth:true}
        }
        UiLabel {text:"The log holds what agents typed, which could include a password at a prompt that was not recognised. Only your account can read it."+(dialog.logFolder?" It is in "+dialog.logFolder+".":"");textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#aaaaaa");font.pixelSize:AppStyle.Typography.px(10)}
        RowLayout {
            IconButton {objectName:"ApprovalShowLog";symbol:"view";text:"Action log…";onClicked:dialog.showLog()}
            UiLabel {objectName:"ApprovalMessage";text:dialog.message;textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true}
            IconButton {symbol:"cancel";text:"Close";onClicked:dialog.close()}
            IconButton {symbol:"accept";text:"Save";onClicked:if(dialog.save())dialog.close()}
        }
      }
    }
    UiDialog {id:logDialog;objectName:"ApprovalLog";anchors.centerIn:parent;modal:true;width:Math.min(760,parent.width-30);height:Math.min(520,parent.height-30);title:"Recent agent actions";standardButtons:Dialog.Close
        contentItem:ColumnLayout {spacing:AppStyle.Density.gap
            UiLabel {text:dialog.logEntries.length?"The newest "+dialog.logEntries.length+" entries, newest first. The log holds what was recorded: everything under Approve All Future Requests, or every agent action when that is chosen below.":"Nothing has been recorded yet.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#aaaaaa");font.pixelSize:AppStyle.Typography.px(11)}
            ListView {id:logList;objectName:"ApprovalLogList";Layout.fillWidth:true;Layout.fillHeight:true;clip:true;model:dialog.logEntries;spacing:4;boundsBehavior:Flickable.StopAtBounds
                ScrollBar.vertical:ScrollBar {}
                delegate:ColumnLayout {
                    required property var modelData
                    width:logList.width-14;spacing:0
                    UiLabel {text:dialog.when(modelData.time)+" · "+(modelData.tab||"")+" · "+(modelData.host||"")+(modelData.under_approve_all?" · under Approve All":"");textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true;color:AppStyle.Theme.color("#aaaaaa");font.pixelSize:AppStyle.Typography.px(10)}
                    UiLabel {text:modelData.action||"";textFormat:Text.PlainText;wrapMode:Text.WrapAnywhere;maximumLineCount:4;elide:Text.ElideRight;Layout.fillWidth:true;font.family:Qt.platform.os==="windows"?"Consolas":"Monospace"}
                    UiLabel {visible:!!modelData.reason;text:modelData.reason||"";textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true;color:AppStyle.Theme.color("#aaaaaa");font.pixelSize:AppStyle.Typography.px(10)}
                }
            }
        }
    }
}
