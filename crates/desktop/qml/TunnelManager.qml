import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Every saved tunnel of every SSH session, each started and stopped on its own, with no terminal.
UiDialog {
    id:dialog
    property var manager
    property var sessions:[]
    property string error:""
    property var pendingExternal:null
    property bool tabTunnels:false
    property var sshSessions:[]
    // The tunnel being edited: its session, and its saved name, empty for a new one.
    property var editing:({session:"",original:""})
    property var pendingRemove:null
    property string editError:""
    readonly property var kinds:["local","remote","dynamic"]
    signal tabTunnelsRequested()
    modal:false;title:"Tunnel manager";standardButtons:Dialog.NoButton
    function call(name,args){return JSON.parse(manager.action(name,JSON.stringify(args||{})))}
    function refresh(){const r=call("tunnels_list");if(!r.ok){error=r.error;return}if(JSON.stringify(r.value.sessions)!==JSON.stringify(sessions))sessions=r.value.sessions;if(JSON.stringify(r.value.ssh_sessions)!==JSON.stringify(sshSessions))sshSessions=r.value.ssh_sessions||[]}
    function openEditor(session,tunnel){
        editing={session:session||(sshSessions.length?sshSessions[0].id:""),original:tunnel?tunnel.name:""}
        const f=tunnel?tunnel.forward:{kind:"local",bind:"127.0.0.1",port:0}
        editSession.currentIndex=Math.max(0,sshSessions.findIndex(s=>s.id===editing.session))
        editName.text=tunnel?tunnel.name:"";editKind.currentIndex=Math.max(0,kinds.indexOf(f.kind))
        editBind.text=f.bind||"127.0.0.1";editPort.text=String(f.port||0)
        editHost.text=f.target_host||"";editTargetPort.text=f.target_port?String(f.target_port):""
        editStart.currentIndex=Math.max(0,startModes.indexOf(tunnel?tunnel.start:"manual"));editReconnect.checked=!!(tunnel && tunnel.reconnect);editLaunchConsent.checked=!!(tunnel && tunnel.start==="launch")
        editExternal.checked=f.allow_external===true;editError="";editor.open()
    }
    function editedSpec(){
        const kind=kinds[editKind.currentIndex]
        const value={kind:kind,bind:editBind.text.trim(),port:Number(editPort.text)||0,allow_external:editExternal.checked}
        if(kind!=="dynamic"){value.target_host=editHost.text.trim();value.target_port=Number(editTargetPort.text)||0}
        return value
    }
    readonly property var startModes:["manual","connect","launch"]
    function saveEdited(){
        const session=editing.original.length?editing.session:(sshSessions[editSession.currentIndex]||{}).id||""
        const r=call("tunnels_save",{session:session,name:editName.text.trim(),original:editing.original,forward:editedSpec(),start:startModes[editStart.currentIndex],reconnect:editReconnect.checked,confirm_launch:editLaunchConsent.checked})
        editError=r.ok?"":r.error;if(r.ok){editor.close();error=""}refresh();return r
    }
    function removeTunnel(session,name){const r=call("tunnels_remove",{session:session,name:name});error=r.ok?"":r.error;refresh();return r}
    function start(session,name,confirmed){
        const r=call("tunnels_start",{session:session,name:name,confirmed:confirmed===true})
        if(!r.ok){error=r.error;refresh();return r}
        if(r.value.confirm){pendingExternal={session:session,name:name};externalDialog.open();return r}
        error="";refresh();return r
    }
    function stop(session,name){const r=call("tunnels_stop",{session:session,name:name});error=r.ok?"":r.error;refresh();return r}
    function respond(session,id,value){const r=call("tunnels_respond",{session:session,request_id:id,response:value});error=r.ok?"":r.error;refresh();return r}
    function disconnect(session){call("tunnels_disconnect",{session:session});refresh()}
    function describe(forward){
        const where=(forward.bind||"127.0.0.1")+":"+forward.port
        if(forward.kind==="dynamic")return "SOCKS5 on "+where
        if(forward.kind==="remote")return "Server "+where+" to "+forward.target_host+":"+forward.target_port
        return where+" to "+forward.target_host+":"+forward.target_port
    }
    function amount(value){const n=Number(value||0);return n<1024?n+" B":n<1048576?(n/1024).toFixed(1)+" KB":(n/1048576).toFixed(1)+" MB"}
    function stateText(t){return ({active:"Running",starting:"Starting",waiting:"Signing in",failed:"Failed",stopped:"Stopped"})[t.state]||t.state}
    function stateColour(t){return ({active:AppStyle.Theme.color("#8fd18f"),starting:AppStyle.Theme.color("#e6d7b0"),waiting:AppStyle.Theme.color("#e6d7b0"),failed:AppStyle.Theme.color("#e4b16b"),stopped:AppStyle.Theme.color("#a8a8a8")})[t.state]||AppStyle.Theme.color("#c8c8c8")}
    onOpened:{error="";refresh()}
    Timer {interval:500;repeat:true;running:dialog.visible;onTriggered:dialog.refresh()}
    contentItem:ColumnLayout {spacing:AppStyle.Density.gap
        UiLabel {text:"Saved tunnels of every SSH session. Starting one signs in to its host in the background, with no terminal, and when a host's last tunnel stops its connection ends. Nothing here starts by itself.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11)}
        UiLabel {visible:dialog.sessions.length===0;text:dialog.sshSessions.length?"No session has saved tunnels yet. Add one here, or save one from an SSH tab's tunnels.":"Save an SSH session first, then add its tunnels here.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#a8a8a8")}
        ListView {id:sessionList;objectName:"TunnelSessions";Layout.fillWidth:true;Layout.fillHeight:true;Layout.minimumHeight:120;clip:true;model:dialog.sessions;spacing:6;boundsBehavior:Flickable.StopAtBounds
            ScrollBar.vertical:ScrollBar {}
            delegate:Rectangle {
                id:hostBox
                required property var modelData
                width:sessionList.width-14;height:hostColumn.implicitHeight+12;color:AppStyle.Theme.color("#1b1b1b");border.color:AppStyle.Theme.color("#3a3a3a")
                ColumnLayout {id:hostColumn;anchors.left:parent.left;anchors.right:parent.right;anchors.top:parent.top;anchors.margins:6;spacing:3
                    RowLayout {Layout.fillWidth:true
                        IconLabel {symbol:"tunnel";text:hostBox.modelData.name+" · "+hostBox.modelData.host;font.bold:true;Layout.fillWidth:true}
                        UiLabel {text:!hostBox.modelData.connected?"Not connected":["ready","busy"].includes(hostBox.modelData.phase)?"Connected":hostBox.modelData.challenge?"Needs an answer":"Connecting";textFormat:Text.PlainText;color:AppStyle.Theme.color("#a8a8a8");font.pixelSize:AppStyle.Typography.px(11)}
                        IconButton {visible:hostBox.modelData.connected;symbol:"cancel";text:"Disconnect";onClicked:dialog.disconnect(hostBox.modelData.id)}
                    }
                    UiLabel {visible:hostBox.modelData.connected && !["ready","busy"].includes(hostBox.modelData.phase) && hostBox.modelData.message.length>0;text:hostBox.modelData.message;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#a8a8a8");font.pixelSize:AppStyle.Typography.px(11)}
                    // A question from the host: its key, or a password, answered here.
                    ColumnLayout {objectName:"TunnelQuestion-"+hostBox.modelData.id;visible:!!hostBox.modelData.challenge;Layout.fillWidth:true;spacing:3
                        UiLabel {text:hostBox.modelData.challenge?(hostBox.modelData.challenge.kind==="host_key"?"This host's key is not known. Its fingerprint is "+hostBox.modelData.challenge.fingerprint+".":hostBox.modelData.challenge.prompt):"";textFormat:Text.PlainText;wrapMode:Text.WrapAnywhere;Layout.fillWidth:true;color:AppStyle.Theme.color("#e6d7b0")}
                        RowLayout {Layout.fillWidth:true
                            UiTextField {id:answer;visible:!!hostBox.modelData.challenge && hostBox.modelData.challenge.kind!=="host_key";Layout.fillWidth:true;echoMode:hostBox.modelData.challenge && hostBox.modelData.challenge.echo?TextInput.Normal:TextInput.Password;onAccepted:dialog.respond(hostBox.modelData.id,hostBox.modelData.challenge.id,text)}
                            Item {Layout.fillWidth:true;visible:!answer.visible}
                            IconButton {symbol:"cancel";text:hostBox.modelData.challenge && hostBox.modelData.challenge.kind==="host_key"?"Reject":"Cancel";onClicked:dialog.disconnect(hostBox.modelData.id)}
                            IconButton {objectName:"TunnelRemember-"+hostBox.modelData.id;visible:!!hostBox.modelData.challenge && hostBox.modelData.challenge.kind==="host_key";symbol:"key";text:"Remember this server";onClicked:dialog.respond(hostBox.modelData.id,hostBox.modelData.challenge.id,"accept_always")}
                            // Not the button Enter presses, for a key nobody has looked at.
                            IconButton {symbol:hostBox.modelData.challenge && hostBox.modelData.challenge.kind==="host_key"?"key":"accept";text:hostBox.modelData.challenge && hostBox.modelData.challenge.kind==="host_key"?"Accept once":"Continue";onClicked:dialog.respond(hostBox.modelData.id,hostBox.modelData.challenge.id,hostBox.modelData.challenge.kind==="host_key"?"accept_once":answer.text)}
                        }
                    }
                    Repeater {model:hostBox.modelData.tunnels
                        delegate:RowLayout {
                            id:tunnelRow
                            required property var modelData
                            Layout.fillWidth:true
                            ColumnLayout {Layout.fillWidth:true;spacing:0
                                RowLayout {
                                    UiLabel {text:tunnelRow.modelData.name;textFormat:Text.PlainText}
                                    UiLabel {text:dialog.stateText(tunnelRow.modelData);color:dialog.stateColour(tunnelRow.modelData);textFormat:Text.PlainText;font.pixelSize:AppStyle.Typography.px(11)}
                                    UiLabel {visible:tunnelRow.modelData.external;text:"Open to other machines";color:AppStyle.Theme.color("#e4b16b");textFormat:Text.PlainText;font.pixelSize:AppStyle.Typography.px(11)}
                                }
                                UiLabel {text:dialog.describe(tunnelRow.modelData.forward)+(tunnelRow.modelData.state==="active"?" · port "+tunnelRow.modelData.port+" · "+tunnelRow.modelData.connections+" connections, "+dialog.amount(tunnelRow.modelData.bytes_sent)+" sent, "+dialog.amount(tunnelRow.modelData.bytes_received)+" received":"");textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true;color:AppStyle.Theme.color("#a8a8a8");font.pixelSize:AppStyle.Typography.px(10)}
                                UiLabel {visible:tunnelRow.modelData.error.length>0;text:tunnelRow.modelData.error;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b");font.pixelSize:AppStyle.Typography.px(10)}
                            }
                            IconButton {objectName:"TunnelEdit-"+hostBox.modelData.id+"-"+tunnelRow.modelData.name;visible:!tunnelRow.modelData.gateway && ["stopped","failed"].includes(tunnelRow.modelData.state);symbol:"edit";text:"Edit";onClicked:dialog.openEditor(hostBox.modelData.id,tunnelRow.modelData)}
                            IconButton {objectName:"TunnelRemove-"+hostBox.modelData.id+"-"+tunnelRow.modelData.name;visible:!tunnelRow.modelData.gateway && ["stopped","failed"].includes(tunnelRow.modelData.state);symbol:"delete";text:"Remove";onClicked:{dialog.pendingRemove={session:hostBox.modelData.id,name:tunnelRow.modelData.name};removeDialog.open()}}
                            IconButton {objectName:"TunnelStart-"+hostBox.modelData.id+"-"+tunnelRow.modelData.name;visible:!tunnelRow.modelData.gateway && ["stopped","failed"].includes(tunnelRow.modelData.state);symbol:"connect";text:"Start";onClicked:dialog.start(hostBox.modelData.id,tunnelRow.modelData.name,false)}
                            IconButton {objectName:"TunnelStop-"+hostBox.modelData.id+"-"+tunnelRow.modelData.name;visible:!tunnelRow.modelData.gateway && !["stopped","failed"].includes(tunnelRow.modelData.state);symbol:"stop";text:"Stop";onClicked:dialog.stop(hostBox.modelData.id,tunnelRow.modelData.name)}
                        }
                    }
                }
            }
        }
        UiLabel {visible:dialog.error.length>0;text:dialog.error;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b")}
        RowLayout {Layout.fillWidth:true
            IconButton {objectName:"TunnelAdd";enabled:dialog.sshSessions.length>0;symbol:"add";text:"Add tunnel…";onClicked:dialog.openEditor("",null)}
            IconButton {visible:dialog.tabTunnels;symbol:"tunnel";text:"This tab's tunnels…";onClicked:dialog.tabTunnelsRequested()}
            Item {Layout.fillWidth:true}
            IconButton {symbol:"cancel";text:"Close";onClicked:dialog.close()}
        }
    }
    UiDialog {id:removeDialog;anchors.centerIn:parent;modal:true;width:Math.min(420,parent.width-40);title:"Remove saved tunnel?";standardButtons:Dialog.Yes|Dialog.No
        UiLabel {text:dialog.pendingRemove?"Remove the saved tunnel \""+dialog.pendingRemove.name+"\" from its session?":"";width:380;wrapMode:Text.WordWrap;textFormat:Text.PlainText}
        onAccepted:{const p=dialog.pendingRemove;dialog.pendingRemove=null;if(p)dialog.removeTunnel(p.session,p.name)}
        onRejected:dialog.pendingRemove=null
    }
    // Adding or changing one saved tunnel. Saving it starts nothing.
    UiDialog {id:editor;objectName:"TunnelEditor";anchors.centerIn:parent;modal:true;width:Math.min(520,parent.width-40);title:dialog.editing.original.length?"Edit tunnel":"Add tunnel";standardButtons:Dialog.NoButton
        readonly property string kind:dialog.kinds[editKind.currentIndex]
        readonly property bool loopback:["127.0.0.1","localhost","::1"].includes(editBind.text.trim().toLowerCase()) || /^127\./.test(editBind.text.trim())
        contentItem:ColumnLayout {spacing:AppStyle.Density.gap
            GridLayout {columns:4;Layout.fillWidth:true;columnSpacing:AppStyle.Density.gap;rowSpacing:AppStyle.Density.gap
                UiLabel {text:"Session";textFormat:Text.PlainText}
                UiComboBox {id:editSession;objectName:"TunnelEditSession";enabled:dialog.editing.original.length===0;model:dialog.sshSessions.map(s=>s.name+" · "+s.host);Layout.columnSpan:3;Layout.fillWidth:true}
                UiLabel {text:"Name";textFormat:Text.PlainText}
                UiTextField {id:editName;objectName:"TunnelEditName";maximumLength:120;selectByMouse:true;Layout.columnSpan:3;Layout.fillWidth:true}
                UiLabel {text:"Type";textFormat:Text.PlainText}
                UiComboBox {id:editKind;objectName:"TunnelEditKind";model:["Local","Remote","Dynamic SOCKS5"];Layout.columnSpan:3;Layout.fillWidth:true}
                UiLabel {text:editor.kind==="remote"?"Listen on server":"Listen on";textFormat:Text.PlainText}
                UiTextField {id:editBind;objectName:"TunnelEditBind";selectByMouse:true;Layout.fillWidth:true}
                UiLabel {text:"Port";textFormat:Text.PlainText}
                UiTextField {id:editPort;objectName:"TunnelEditPort";selectByMouse:true;validator:IntValidator {bottom:0;top:65535}Layout.preferredWidth:80}
                UiLabel {visible:editor.kind!=="dynamic";text:editor.kind==="remote"?"Destination from here":"Destination from server";textFormat:Text.PlainText}
                UiTextField {id:editHost;objectName:"TunnelEditHost";visible:editor.kind!=="dynamic";selectByMouse:true;placeholderText:"Host";Layout.fillWidth:true}
                UiLabel {visible:editor.kind!=="dynamic";text:"Port";textFormat:Text.PlainText}
                UiTextField {id:editTargetPort;objectName:"TunnelEditTargetPort";visible:editor.kind!=="dynamic";selectByMouse:true;validator:IntValidator {bottom:1;top:65535}Layout.preferredWidth:80}
            }
            UiCheckBox {id:editExternal;objectName:"TunnelEditExternal";visible:!editor.loopback;Layout.fillWidth:true;text:"Let other machines connect. Anyone who can reach this port can use this tunnel, without signing in."}
            RowLayout {Layout.fillWidth:true
                UiLabel {text:"Start";textFormat:Text.PlainText}
                UiComboBox {id:editStart;objectName:"TunnelEditStart";Layout.fillWidth:true;model:["When I press Start","When this session connects","When LinXTerm starts"]}
            }
            UiCheckBox {id:editReconnect;objectName:"TunnelEditReconnect";text:"Connect again if the connection is lost";Layout.fillWidth:true}
            UiCheckBox {id:editLaunchConsent;objectName:"TunnelEditLaunchConsent";visible:editStart.currentIndex===2;Layout.fillWidth:true;text:"LinXTerm may connect to this host by itself each time it starts."}
            UiLabel {text:"A password this connection needs is asked for here, in the tunnel manager. Sessions imported from a file always start their tunnels by request.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#a8a8a8");font.pixelSize:AppStyle.Typography.px(11)}
            UiLabel {visible:dialog.editError.length>0;text:dialog.editError;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b")}
            RowLayout {Layout.fillWidth:true
                Item {Layout.fillWidth:true}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:editor.close()}
                IconButton {objectName:"TunnelEditSave";symbol:"accept";text:"Save";enabled:editName.text.trim().length>0;onClicked:dialog.saveEdited()}
            }
        }
    }
    UiDialog {id:externalDialog;anchors.centerIn:parent;modal:true;width:Math.min(460,parent.width-40);title:"Let other machines connect?";standardButtons:Dialog.Yes|Dialog.No
        UiLabel {text:"This saved tunnel listens where other machines can reach it, and anyone who can reach its port can use it, without signing in. Start it?";width:420;wrapMode:Text.WordWrap;textFormat:Text.PlainText}
        onAccepted:{const p=dialog.pendingExternal;dialog.pendingExternal=null;if(p)dialog.start(p.session,p.name,true)}
        onRejected:dialog.pendingExternal=null
    }
}
