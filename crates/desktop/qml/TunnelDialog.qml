import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Forwards on the selected SSH tab's existing file connection. The rules live in the core.
UiDialog {
    id:dialog
    required property var manager
    property string target:""
    property bool sshSelected:false
    property var snapshot:({phase:"not_connected",forwards:[]})
    property string error:""
    property var saved:({saved:false,tunnels:[]})
    property var pendingExternal:null
    readonly property bool connected:["ready","busy"].includes(snapshot.phase)
    readonly property var forwards:snapshot.forwards || []
    readonly property var kinds:["local","remote","dynamic"]
    readonly property string kind:kinds[kindBox.currentIndex]
    readonly property bool loopbackBind:["127.0.0.1","localhost","::1"].includes(bindField.text.trim().toLowerCase()) || /^127\./.test(bindField.text.trim())
    signal connectRequested()
    title:"SSH tunnels";modal:false;standardButtons:Dialog.NoButton
    closePolicy:Popup.CloseOnEscape
    function act(command,payload){return JSON.parse(manager.sftp_action(command,JSON.stringify(Object.assign({id:target},payload)),""))}
    function poll(){
        if(!sshSelected || !target.length){snapshot={phase:"not_connected",forwards:[]};return}
        const value=act("status",{})
        if(value.ok)snapshot=value
    }
    function loadSaved(){
        if(!sshSelected || !target.length){saved={saved:false,tunnels:[]};return}
        const result=JSON.parse(manager.action("session_tunnels",JSON.stringify({id:target})))
        saved=result.ok?result.value:{saved:false,tunnels:[]}
    }
    function saveTunnel(name,value){
        const result=JSON.parse(manager.action("save_tunnel",JSON.stringify({id:target,name:name,forward:value || spec()})))
        error=result.ok?"":result.error
        if(result.ok)nameField.clear()
        loadSaved()
        return result
    }
    function removeSaved(name){
        const result=JSON.parse(manager.action("remove_tunnel",JSON.stringify({id:target,name:name})))
        error=result.ok?"":result.error
        loadSaved()
        return result
    }
    function isExternal(forward){return !["127.0.0.1","localhost","::1"].includes(String(forward.bind || "127.0.0.1").toLowerCase()) && !/^127\./.test(forward.bind || "127.0.0.1")}
    // A saved session file may have come from someone else, so this consent is given at each start.
    function startSaved(item,confirmed){
        if(isExternal(item.forward) && !confirmed){pendingExternal=item;externalDialog.open();return null}
        return add(item.forward)
    }
    function isRunning(forward){
        return forwards.some(f=>f.kind===forward.kind && f.state!=="failed" && f.bind===(forward.bind || "127.0.0.1") && (!forward.port || f.port===forward.port) && f.target===(forward.target_host?forward.target_host+":"+forward.target_port:""))
    }
    function describeSaved(forward){
        const listen=(forward.bind || "127.0.0.1")+":"+(forward.port || "automatic")
        return kindName(forward.kind)+": "+(forward.kind==="remote"?"on the server ":"")+listen+(forward.target_host?" → "+forward.target_host+":"+forward.target_port:"")
    }
    function spec(){
        const value={kind:kind,bind:bindField.text.trim(),port:Number(portField.text),allow_external:externalBox.checked}
        if(kind!=="dynamic"){value.target_host=hostField.text.trim();value.target_port=Number(targetPort.text)}
        return value
    }
    function add(value){
        error=""
        const result=act("add_forward",{forward:value || spec()})
        if(!result.ok)error=result.error
        poll()
        return result
    }
    function remove(id){const result=act("remove_forward",{forward_id:id});if(!result.ok)error=result.error;poll();return result}
    function amount(value){
        const units=["B","KB","MB","GB","TB","PB","EB"];let number=Number(value || 0),unit=0
        while(number>=1000 && unit<units.length-1){number/=1000;unit++}
        return (unit?number.toLocaleString(Qt.locale(),"f",1):String(number))+" "+units[unit]
    }
    function kindName(value){return {local:"Local",remote:"Remote",dynamic:"Dynamic SOCKS5"}[value] || value}
    function describe(forward){
        const listen=forward.bind+":"+(forward.port || "automatic")
        const on=forward.kind==="remote"?"on the server ":""
        return kindName(forward.kind)+": "+on+listen+(forward.target.length?" → "+forward.target:"")
    }
    function details(forward){
        if(forward.state==="failed" || forward.state==="stopped")return forward.error
        const text=forward.connections+(forward.connections===1?" connection, ":" connections, ")+forward.active_connections+" open · sent "+amount(forward.bytes_sent)+" · received "+amount(forward.bytes_received)
        return text+(forward.refused_connections?" · "+forward.refused_connections+" refused at the limit":"")
    }
    onVisibleChanged:if(visible){poll();loadSaved()}
    onTargetChanged:{error="";poll();loadSaved()}
    Timer {interval:400;repeat:true;running:dialog.visible;onTriggered:dialog.poll()}
    UiDialog {id:externalDialog;anchors.centerIn:parent;modal:true;width:Math.min(460,parent.width-40);title:"Let other machines connect?";standardButtons:Dialog.NoButton;closePolicy:Popup.CloseOnEscape
        contentItem:ColumnLayout {spacing:AppStyle.Density.gap
            UiLabel {text:"This saved tunnel listens on "+((dialog.pendingExternal || {forward:{}}).forward.bind || "")+". Anyone who can reach that port can use it, without signing in.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true}
            RowLayout {Layout.alignment:Qt.AlignHCenter
                IconButton {symbol:"accept";text:"Start anyway";onClicked:{externalDialog.close();dialog.startSaved(dialog.pendingExternal,true)}}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:externalDialog.close()}
            }
        }
    }
    contentItem:ColumnLayout {
        spacing:AppStyle.Density.gap
        UiLabel {
            visible:!dialog.sshSelected;text:"Select an SSH tab to manage its tunnels.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#aaaaaa")
        }
        RowLayout {
            visible:dialog.sshSelected && !dialog.connected;Layout.fillWidth:true
            UiLabel {text:"Tunnels use this tab's file connection, which is not connected.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#aaaaaa")}
            IconButton {symbol:"connect";text:"Connect";onClicked:dialog.connectRequested()}
        }
        GridLayout {
            visible:dialog.sshSelected;enabled:dialog.connected;columns:4;Layout.fillWidth:true;columnSpacing:AppStyle.Density.gap;rowSpacing:AppStyle.Density.gap
            UiLabel {text:"Type";textFormat:Text.PlainText}
            UiComboBox {id:kindBox;model:["Local","Remote","Dynamic SOCKS5"];Layout.columnSpan:3;Layout.fillWidth:true}
            UiLabel {text:dialog.kind==="remote"?"Listen on server":"Listen on";textFormat:Text.PlainText}
            UiTextField {id:bindField;text:"127.0.0.1";selectByMouse:true;Layout.fillWidth:true}
            UiLabel {text:"Port";textFormat:Text.PlainText}
            UiTextField {id:portField;text:"0";selectByMouse:true;validator:IntValidator {bottom:0;top:65535}Layout.preferredWidth:80}
            UiLabel {visible:dialog.kind!=="dynamic";text:dialog.kind==="remote"?"Destination from here":"Destination from server";textFormat:Text.PlainText}
            UiTextField {id:hostField;visible:dialog.kind!=="dynamic";selectByMouse:true;placeholderText:"Host";Layout.fillWidth:true}
            UiLabel {visible:dialog.kind!=="dynamic";text:"Port";textFormat:Text.PlainText}
            UiTextField {id:targetPort;visible:dialog.kind!=="dynamic";selectByMouse:true;validator:IntValidator {bottom:1;top:65535}Layout.preferredWidth:80}
        }
        UiLabel {
            visible:dialog.sshSelected;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#aaaaaa")
            text:dialog.kind==="local"?"Connections to this port on this computer go through the SSH server to the destination. Port 0 picks a free port.":dialog.kind==="remote"?"Connections to this port on the SSH server come back through this computer to the destination. The server's settings can restrict this.":"Programs using this computer's port as a SOCKS5 proxy connect through the SSH server to any destination they ask for."
        }
        UiCheckBox {
            id:externalBox;visible:dialog.sshSelected && !dialog.loopbackBind;Layout.fillWidth:true
            text:"Let other machines connect. Anyone who can reach this port can use this tunnel, without signing in."
        }
        RowLayout {
            visible:dialog.sshSelected;Layout.fillWidth:true
            UiLabel {text:dialog.error;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b");font.pixelSize:AppStyle.Typography.px(11)}
            UiTextField {id:nameField;visible:dialog.saved.saved;Layout.preferredWidth:160;selectByMouse:true;maximumLength:120;placeholderText:"Name to save as"}
            IconButton {symbol:"save";text:"Save";visible:dialog.saved.saved;enabled:nameField.text.trim().length>0;onClicked:dialog.saveTunnel(nameField.text.trim())}
            IconButton {symbol:"add";text:"Start tunnel";enabled:dialog.connected && dialog.forwards.length<16;onClicked:dialog.add()}
        }
        UiLabel {visible:dialog.saved.tunnels.length>0;text:"Saved for this session";textFormat:Text.PlainText;font.bold:true;font.pixelSize:AppStyle.Typography.px(11)}
        ListView {
            id:savedRows;visible:dialog.saved.tunnels.length>0;Layout.fillWidth:true;Layout.preferredHeight:Math.min(130,contentHeight);clip:true;spacing:2;model:dialog.saved.tunnels
            ScrollBar.vertical:ScrollBar {}
            delegate:Rectangle {
                id:savedRow;required property var modelData
                width:savedRows.width;height:savedContent.implicitHeight+8;color:AppStyle.Theme.color("#252525")
                readonly property bool running:dialog.isRunning(modelData.forward)
                RowLayout {
                    id:savedContent;anchors.left:parent.left;anchors.right:parent.right;anchors.verticalCenter:parent.verticalCenter;anchors.margins:6
                    ColumnLayout {
                        Layout.fillWidth:true;spacing:1
                        UiLabel {text:savedRow.modelData.name;textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true}
                        UiLabel {text:dialog.describeSaved(savedRow.modelData.forward)+(dialog.isExternal(savedRow.modelData.forward)?" · open to other machines":"")+(savedRow.running?" · running":"");textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(10);color:AppStyle.Theme.color("#aaaaaa")}
                    }
                    IconButton {symbol:"connect";text:"Start";enabled:dialog.connected && !savedRow.running && dialog.forwards.length<16;onClicked:dialog.startSaved(savedRow.modelData,false)}
                    IconButton {symbol:"delete";text:"Forget";onClicked:dialog.removeSaved(savedRow.modelData.name)}
                }
            }
        }
        Rectangle {height:1;color:AppStyle.Theme.color("#444444");Layout.fillWidth:true}
        ListView {
            id:rows;Layout.fillWidth:true;Layout.fillHeight:true;Layout.minimumHeight:90;clip:true;spacing:2;model:dialog.forwards
            ScrollBar.vertical:ScrollBar {}
            delegate:Rectangle {
                required property var modelData
                width:rows.width;height:row.implicitHeight+8;color:AppStyle.Theme.color("#252525")
                RowLayout {
                    id:row;anchors.left:parent.left;anchors.right:parent.right;anchors.verticalCenter:parent.verticalCenter;anchors.margins:6
                    ColumnLayout {
                        Layout.fillWidth:true;spacing:1
                        UiLabel {text:dialog.describe(parent.parent.parent.modelData);textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true}
                        UiLabel {
                            readonly property var item:parent.parent.parent.modelData
                            text:(item.external?"Open to other machines · ":"")+dialog.details(item)+(item.last_connection_error.length && item.state==="active"?"\nLast problem: "+item.last_connection_error:"")
                            textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(10);color:item.state==="active"?AppStyle.Theme.color("#aaaaaa"):AppStyle.Theme.color("#e4b16b")
                        }
                    }
                    IconButton {symbol:"stop";text:parent.parent.modelData.state==="active"?"Stop":"Remove";onClicked:dialog.remove(parent.parent.modelData.id)}
                }
            }
        }
        UiLabel {
            text:"Tunnels last while this tab's file connection stays connected. Saved ones start only when you press Start.";visible:dialog.sshSelected;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(10);color:AppStyle.Theme.color("#aaaaaa")
        }
        RowLayout {
            Layout.alignment:Qt.AlignRight
            IconButton {symbol:"cancel";text:"Close";onClicked:dialog.close()}
        }
    }
}
