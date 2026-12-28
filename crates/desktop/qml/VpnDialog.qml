import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Saved VPNs on the left; the chosen one's settings and its connection on the right. A VPN is
// reached through its SOCKS5 port and forwarded ports on 127.0.0.1, by the programs set to use
// them: this computer's own routes do not change. Nothing here connects by itself.
UiDialog {
    id:dialog
    objectName:"VpnDialog"
    property var manager
    property var profiles:[]
    property var connections:({})
    property string chosenId:""
    property string error:""
    property string note:""
    readonly property var chosen:profiles.find(p=>p.id===chosenId) || null
    readonly property var connection:chosenId.length && connections[chosenId]?connections[chosenId]:null
    readonly property string phase:connection?connection.phase:""
    readonly property bool active:["signing_in","waiting","connecting","connected","reconnecting","stopping"].includes(phase)
    readonly property var systems:["","Windows","Linux","Mac"]
    // GlobalProtect, AnyConnect, FortiGate and WireGuard.
    readonly property var kindIds:["globalprotect","anyconnect","fortinet","wireguard"]
    readonly property string kind:kindIds[kindBox.currentIndex] || "globalprotect"
    property var remembered:({})
    property string publicKey:""
    readonly property bool hasSecret:!!chosen && remembered[chosen.id]===true
    // The box says how things stand: ticked while a password is kept, so that a new one typed replaces it
    // once the VPN connects, as after a change of password at work.
    onHasSecretChanged:rememberBox.checked=hasSecret
    onChosenIdChanged:rememberBox.checked=hasSecret
    signal copyRequested(string text)
    modal:false;title:"VPN connections";standardButtons:Dialog.NoButton
    function call(name,args){return JSON.parse(manager.action(name,JSON.stringify(args||{})))}
    function take(r){
        if(!r.ok){error=r.error;return r}
        error=""
        if(JSON.stringify(r.value.profiles)!==JSON.stringify(profiles))profiles=r.value.profiles
        if(JSON.stringify(r.value.connections)!==JSON.stringify(connections))connections=r.value.connections
        if(r.value.remembered && JSON.stringify(r.value.remembered)!==JSON.stringify(remembered))remembered=r.value.remembered
        return r
    }
    function refresh(){const r=call("vpn_list");if(!r.ok){error=r.error;return r}if(JSON.stringify(r.value.profiles)!==JSON.stringify(profiles))profiles=r.value.profiles;if(JSON.stringify(r.value.connections)!==JSON.stringify(connections))connections=r.value.connections;if(r.value.remembered && JSON.stringify(r.value.remembered)!==JSON.stringify(remembered))remembered=r.value.remembered;return r}
    function choose(id){chosenId=id;fill();note=""}
    function fill(){
        const p=chosen || {name:"",kind:"globalprotect",address:"",gateway_only:false,gateway:"",user:"",report_os:"",socks_port:0,accepted_certificate:""}
        nameField.text=p.name;addressField.text=p.address;gatewayOnly.checked=!!p.gateway_only;gatewayField.text=p.gateway||""
        userField.text=p.user||"";systemBox.currentIndex=Math.max(0,systems.indexOf(p.report_os||""));socksField.text=p.socks_port?String(p.socks_port):""
        kindBox.currentIndex=Math.max(0,kindIds.indexOf(p.kind||"globalprotect"));groupField.text=p.group||""
        const w=p.wireguard || {public_key:"",address:"",dns:[],allowed_ips:[],keepalive:0,mtu:0}
        wgPeerKey.text=w.public_key;wgAddress.text=w.address;wgDns.text=(w.dns||[]).join(", ");wgAllowed.text=(w.allowed_ips||[]).join(", ");wgKeepalive.text=w.keepalive?String(w.keepalive):"";wgMtu.text=w.mtu?String(w.mtu):""
        passwordField.text="";answerField.text="";publicKey=""
    }
    function edited(){
        const gp=kind==="globalprotect",list=t=>t.split(",").map(x=>x.trim()).filter(x=>x.length)
        const profile={id:chosen?chosen.id:"",name:nameField.text,kind:kind,address:addressField.text,gateway_only:gp && gatewayOnly.checked,gateway:gp?gatewayField.text:"",
            user:kind==="wireguard"?"":userField.text,accepted_certificate:chosen?chosen.accepted_certificate:"",report_os:gp?systems[systemBox.currentIndex]:"",socks_port:Number(socksField.text)||0}
        if(kind==="anyconnect" || kind==="fortinet")profile.group=groupField.text.trim()
        if(kind==="wireguard"){const w={public_key:wgPeerKey.text.trim(),address:wgAddress.text.trim(),keepalive:Number(wgKeepalive.text)||0,mtu:Number(wgMtu.text)||0};w.dns=list(wgDns.text);w.allowed_ips=list(wgAllowed.text);profile.wireguard=w}
        return profile
    }
    // A WireGuard configuration file: a VPN made from it, its keys kept in the vault.
    function importWireguard(path){const r=take(call("vpn_import_wireguard",{path:path,name:nameField.text.trim()}));if(r.ok){chosenId=r.value.saved;fill();note="Imported. This computer's keys are in the vault, never in the VPN's settings."}return r}
    function showKey(fresh){const r=take(call("vpn_wireguard_key",{id:chosenId,new:fresh===true}));if(r.ok){publicKey=r.value.public_key;note=fresh?"A new key: give its public half to the peer's administrator.":""}return r}
    function forgetSecret(){const r=take(call("vpn_forget_password",{id:chosenId}));if(r.ok)note=kind==="wireguard"?"This computer's keys for this VPN are gone from the vault.":"The password is no longer kept.";return r}
    function startNew(){chosenId="";fill();nameField.forceActiveFocus();note="";error=""}
    function save(){const r=take(call("vpn_save",{profile:edited()}));if(r.ok){chosenId=r.value.saved;note="Saved. Nothing is connected until you press Connect."}return r}
    function remove(){if(!chosen)return;const r=take(call("vpn_remove",{id:chosen.id}));if(r.ok){chosenId="";fill()}return r}
    function connectVpn(){
        if(!chosen)return {ok:false,error:"Save the VPN first."}
        const r=take(call("vpn_connect",{id:chosen.id,user:userField.text,password:passwordField.text,remember:rememberBox.checked}))
        passwordField.text="";if(r.ok)note="";return r
    }
    function disconnectVpn(){if(chosen)return take(call("vpn_disconnect",{id:chosen.id}))}
    function answer(){const r=take(call("vpn_answer",{id:chosenId,answer:answerField.text}));answerField.text="";return r}
    // A web sign-in (SAML): the portal's page, then the company's, in a window of its own. A page
    // a person closed is not shown again by itself.
    readonly property var signInPage:connection && phase==="waiting" && connection.prompt && connection.prompt.page?connection.prompt.page:null
    property string signInShown:""
    property string signInFor:""
    property string signInProblem:""
    readonly property var signInView:signInPlace.item
    function signInKey(){return signInPage?chosenId+" "+signInPage.server+" "+signInPage.method+" "+signInPage.url:""}
    onSignInPageChanged:{
        if(!signInPage){if(signInDialog.visible)signInDialog.close();signInShown="";return}
        if(signInKey()!==signInShown)showSignIn()
    }
    function showSignIn(){
        if(!signInPage)return
        signInShown=signInKey();signInFor=chosenId
        if(signInDialog.visible)loadSignIn();else signInDialog.open()
    }
    function loadSignIn(){
        signInProblem="";signInPlace.clear()
        if(!signInPage)return
        if(!signInPlace.open("VpnSignInPage.qml",{start:signInPage}))signInProblem=manager.from_store?"This VPN signs in on a web page, which needs a browser inside LinXTerm. LinXTerm from the Microsoft Store does not have one, so it cannot sign in to this VPN.":"Signing in on a web page needs the browser engine, which LinXTerm did not find here: a browser tab says how to add it."
    }
    function cancelSignIn(){signInDialog.close();return disconnectVpn()}
    function trust(){
        if(!connection)return
        const r=take(call("vpn_trust",{id:chosenId,fingerprint:connection.untrusted_certificate}))
        if(r.ok)note="The certificate is trusted for this VPN. Enter the password again to connect."
        return r
    }
    function forgetCertificate(){const r=take(call("vpn_forget_certificate",{id:chosenId}));if(r.ok)note="Only certificates this computer trusts are accepted now.";return r}
    function forward(){
        const r=take(call("vpn_forward",{id:chosenId,port:Number(forwardPort.text)||0,target:forwardHost.text.trim(),target_port:Number(forwardTargetPort.text)||0}))
        if(r.ok){forwardHost.text="";forwardTargetPort.text="";forwardPort.text=""}
        return r
    }
    function unforward(port){return take(call("vpn_unforward",{id:chosenId,port:port}))}
    function phaseText(p){return ({signing_in:"Signing in",waiting:"Waiting for your answer",connecting:"Connecting",connected:"Connected",reconnecting:"Reconnecting",stopping:"Disconnecting",stopped:"Not connected",failed:"Failed"})[p]||"Not connected"}
    function phaseColour(p){return p==="connected"?AppStyle.Theme.color("#8fd18f"):p==="failed"?AppStyle.Theme.color("#e4b16b"):["","stopped"].includes(p)?AppStyle.Theme.color("#a8a8a8"):AppStyle.Theme.color("#e6d7b0")}
    function amount(value){const n=Number(value||0);return n<1024?n+" B":n<1048576?(n/1024).toFixed(1)+" KB":(n/1048576).toFixed(1)+" MB"}
    function at(seconds){return new Date(seconds*1000).toLocaleTimeString(Qt.locale(),Locale.ShortFormat)}
    // Opened for a session that goes through a VPN: that VPN is chosen, with why.
    property string openFor:""
    property string openNote:""
    // A session a person opened, whose VPN's password is kept: the VPN signs in by itself, as a remote desktop
    // with a kept password does. A question, such as a one-time code, waits here for the person.
    property bool openSignsIn:false
    function openOn(id,text,signsIn){openFor=id;openNote=text;openSignsIn=signsIn===true;if(visible){choose(id);note=text;signInKept()}else open()}
    function signInKept(){
        const text=note,wanted=openSignsIn;openFor="";openNote="";openSignsIn=false
        if(wanted && hasSecret && !active && connectVpn().ok)note=text
    }
    onOpened:{error="";note="";refresh();if(openFor.length){chosenId=openFor;note=openNote}if(!chosen && profiles.length)chosenId=profiles[0].id;fill();signInKept()}
    Timer {interval:500;repeat:true;running:dialog.visible;onTriggered:dialog.refresh()}
    contentItem:ColumnLayout {spacing:AppStyle.Density.gap
        UiLabel {text:"A VPN here is used only by what you point at it: its SOCKS5 port, or a port forwarded into it, on this computer alone. This computer's own network, routes and name servers stay as they are. Built in: GlobalProtect, Cisco AnyConnect, FortiGate SSL VPN and WireGuard.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11)}
        RowLayout {Layout.fillWidth:true;Layout.fillHeight:true;spacing:AppStyle.Density.gap
            ColumnLayout {Layout.fillWidth:false;Layout.preferredWidth:210;Layout.maximumWidth:210;Layout.fillHeight:true;spacing:4
                ListView {id:list;objectName:"VpnList";Layout.fillWidth:true;Layout.fillHeight:true;clip:true;model:dialog.profiles;boundsBehavior:Flickable.StopAtBounds
                    ScrollBar.vertical:ScrollBar {}
                    delegate:ItemDelegate {
                        id:entry
                        required property var modelData
                        width:list.width;height:Math.max(40,implicitContentHeight+topPadding+bottomPadding);Accessible.name:AppStyle.Typography.textsIn(contentItem);highlighted:entry.modelData.id===dialog.chosenId
                        readonly property string phase:dialog.connections[entry.modelData.id]?dialog.connections[entry.modelData.id].phase:""
                        onClicked:dialog.choose(entry.modelData.id)
                        contentItem:ColumnLayout {spacing:0
                            IconLabel {symbol:"vpn";text:entry.modelData.name;Layout.fillWidth:true}
                            UiLabel {text:dialog.phaseText(entry.phase);color:dialog.phaseColour(entry.phase);textFormat:Text.PlainText;font.pixelSize:AppStyle.Typography.px(10)}
                        }
                    }
                }
                UiLabel {visible:dialog.profiles.length===0;text:"No VPN yet: press New.";textFormat:Text.PlainText;color:AppStyle.Theme.color("#a8a8a8")}
                RowLayout {
                    IconButton {objectName:"VpnNew";symbol:"add";text:"New";onClicked:dialog.startNew()}
                    IconButton {objectName:"VpnRemove";symbol:"delete";text:"Remove";enabled:!!dialog.chosen && !dialog.active;onClicked:removeDialog.open()}
                }
            }
            Flickable {Layout.fillWidth:true;Layout.fillHeight:true;clip:true;contentHeight:details.implicitHeight;boundsBehavior:Flickable.StopAtBounds
                ScrollBar.vertical:ScrollBar {}
                ColumnLayout {id:details;width:parent.width-14;spacing:AppStyle.Density.gap
                    GridLayout {columns:2;Layout.fillWidth:true;columnSpacing:AppStyle.Density.gap;rowSpacing:4;enabled:!dialog.active
                        UiLabel {text:"Name";textFormat:Text.PlainText}
                        UiTextField {id:nameField;objectName:"VpnName";maximumLength:80;selectByMouse:true;Layout.fillWidth:true}
                        UiLabel {text:"Type";textFormat:Text.PlainText}
                        UiComboBox {id:kindBox;objectName:"VpnKind";model:["GlobalProtect","Cisco AnyConnect","FortiGate SSL VPN","WireGuard"];Layout.fillWidth:true}
                        UiLabel {text:dialog.kind==="wireguard"?"Endpoint":dialog.kind!=="globalprotect"?"Server":gatewayOnly.checked?"Gateway":"Portal";textFormat:Text.PlainText}
                        UiTextField {id:addressField;objectName:"VpnAddress";selectByMouse:true;placeholderText:dialog.kind==="wireguard"?"vpn.example.com:51820":"vpn.example.com";Layout.fillWidth:true}
                        Item {width:1;height:1;visible:dialog.kind==="globalprotect"}
                        UiCheckBox {id:gatewayOnly;objectName:"VpnGatewayOnly";visible:dialog.kind==="globalprotect";text:"This is a gateway, not a portal";Layout.fillWidth:true}
                        UiLabel {visible:dialog.kind==="globalprotect" && !gatewayOnly.checked;text:"Gateway";textFormat:Text.PlainText}
                        UiTextField {id:gatewayField;objectName:"VpnGateway";visible:dialog.kind==="globalprotect" && !gatewayOnly.checked;selectByMouse:true;placeholderText:"The first the portal offers";Layout.fillWidth:true}
                        UiLabel {visible:dialog.kind==="anyconnect" || dialog.kind==="fortinet";text:dialog.kind==="fortinet"?"Realm":"Group";textFormat:Text.PlainText}
                        UiTextField {id:groupField;objectName:"VpnGroup";visible:dialog.kind==="anyconnect" || dialog.kind==="fortinet";selectByMouse:true;placeholderText:"The server's own";Layout.fillWidth:true}
                        UiLabel {visible:dialog.kind!=="wireguard";text:"User name";textFormat:Text.PlainText}
                        UiTextField {id:userField;objectName:"VpnUser";visible:dialog.kind!=="wireguard";maximumLength:128;selectByMouse:true;Layout.fillWidth:true}
                        UiLabel {visible:dialog.kind==="globalprotect";text:"Tell the VPN this computer runs";textFormat:Text.PlainText}
                        UiComboBox {id:systemBox;objectName:"VpnReportOs";visible:dialog.kind==="globalprotect";model:["Its own system","Windows","Linux","Mac"];Layout.fillWidth:true}
                        // WireGuard's peer, and this computer inside; its keys are in the vault.
                        UiLabel {visible:dialog.kind==="wireguard";text:"Peer's public key";textFormat:Text.PlainText}
                        UiTextField {id:wgPeerKey;objectName:"VpnWgPeerKey";visible:dialog.kind==="wireguard";selectByMouse:true;placeholderText:"Base64, 44 characters";Layout.fillWidth:true}
                        UiLabel {visible:dialog.kind==="wireguard";text:"This computer inside";textFormat:Text.PlainText}
                        UiTextField {id:wgAddress;objectName:"VpnWgAddress";visible:dialog.kind==="wireguard";selectByMouse:true;placeholderText:"10.0.0.2/32";Layout.fillWidth:true}
                        UiLabel {visible:dialog.kind==="wireguard";text:"Name servers";textFormat:Text.PlainText}
                        UiTextField {id:wgDns;objectName:"VpnWgDns";visible:dialog.kind==="wireguard";selectByMouse:true;placeholderText:"10.0.0.1";Layout.fillWidth:true}
                        UiLabel {visible:dialog.kind==="wireguard";text:"Allowed addresses";textFormat:Text.PlainText}
                        UiTextField {id:wgAllowed;objectName:"VpnWgAllowed";visible:dialog.kind==="wireguard";selectByMouse:true;placeholderText:"10.0.0.0/24";Layout.fillWidth:true}
                        UiLabel {visible:dialog.kind==="wireguard";text:"Keepalive (seconds) and MTU";textFormat:Text.PlainText}
                        RowLayout {visible:dialog.kind==="wireguard";Layout.fillWidth:true
                            UiTextField {id:wgKeepalive;objectName:"VpnWgKeepalive";selectByMouse:true;placeholderText:"None";validator:IntValidator {bottom:0;top:65535}Layout.preferredWidth:90}
                            UiTextField {id:wgMtu;objectName:"VpnWgMtu";selectByMouse:true;placeholderText:"1420";validator:IntValidator {bottom:0;top:9000}Layout.preferredWidth:90}
                        }
                        UiLabel {text:"SOCKS5 port";textFormat:Text.PlainText}
                        UiTextField {id:socksField;objectName:"VpnSocksPort";selectByMouse:true;placeholderText:"Any free port";validator:IntValidator {bottom:0;top:65535}Layout.preferredWidth:120}
                    }
                    UiLabel {visible:!!dialog.connection && dialog.connection.gateways.length>1 && !gatewayOnly.checked;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#a8a8a8");font.pixelSize:AppStyle.Typography.px(11)
                        text:dialog.connection?"The portal offers: "+dialog.connection.gateways.map(g=>g.name+" ("+g.address+")").join(", "):""}
                    RowLayout {Layout.fillWidth:true
                        UiLabel {objectName:"VpnCertificate";Layout.fillWidth:true;wrapMode:Text.WrapAnywhere;textFormat:Text.PlainText;color:AppStyle.Theme.color("#a8a8a8");font.pixelSize:AppStyle.Typography.px(11)
                            text:dialog.chosen && dialog.chosen.accepted_certificate.length?"Also trusted: the certificate "+dialog.chosen.accepted_certificate:"Certificates: only those this computer trusts"}
                        IconButton {objectName:"VpnForgetCertificate";visible:!!dialog.chosen && dialog.chosen.accepted_certificate.length>0;enabled:!dialog.active;symbol:"delete";text:"Forget";onClicked:dialog.forgetCertificate()}
                    }
                    RowLayout {Layout.fillWidth:true;visible:dialog.kind==="wireguard"
                        UiLabel {objectName:"VpnWgPublicKey";Layout.fillWidth:true;wrapMode:Text.WrapAnywhere;textFormat:Text.PlainText;color:AppStyle.Theme.color("#a8a8a8");font.pixelSize:AppStyle.Typography.px(11)
                            text:dialog.publicKey.length?"This computer's public key, for the peer: "+dialog.publicKey:dialog.hasSecret?"This computer's key is in the vault.":"No key on this computer yet: import a configuration, or make a new key."}
                        IconButton {objectName:"VpnWgImport";symbol:"import";text:"Import configuration…";enabled:!dialog.active;onClicked:wgPicker.open()}
                        IconButton {objectName:"VpnWgShowKey";symbol:"key";text:"Public key";visible:dialog.hasSecret;onClicked:dialog.showKey(false)}
                        IconButton {objectName:"VpnWgNewKey";symbol:"add";text:"New key";enabled:!!dialog.chosen && !dialog.active;onClicked:dialog.showKey(true)}
                    }
                    RowLayout {Layout.fillWidth:true
                        Item {Layout.fillWidth:true}
                        IconButton {objectName:"VpnSave";symbol:"save";text:"Save";enabled:!dialog.active && nameField.text.trim().length>0 && addressField.text.trim().length>0;onClicked:dialog.save()}
                    }
                    // The connection.
                    Rectangle {Layout.fillWidth:true;implicitHeight:connectionColumn.implicitHeight+14;color:AppStyle.Theme.color("#1b1b1b");border.color:AppStyle.Theme.color("#3a3a3a");visible:!!dialog.chosen
                        ColumnLayout {id:connectionColumn;anchors.left:parent.left;anchors.right:parent.right;anchors.top:parent.top;anchors.margins:7;spacing:4
                            RowLayout {Layout.fillWidth:true
                                UiLabel {objectName:"VpnState";text:dialog.phaseText(dialog.phase);color:dialog.phaseColour(dialog.phase);font.bold:true;textFormat:Text.PlainText}
                                UiLabel {Layout.fillWidth:true;visible:dialog.phase!=="failed";text:dialog.connection?dialog.connection.message:"";elide:Text.ElideRight;textFormat:Text.PlainText;color:AppStyle.Theme.color("#a8a8a8");font.pixelSize:AppStyle.Typography.px(11)}
                            }
                            UiLabel {objectName:"VpnProblem";visible:dialog.phase==="failed";text:dialog.connection?dialog.connection.message:"";wrapMode:Text.WordWrap;Layout.fillWidth:true;textFormat:Text.PlainText;color:AppStyle.Theme.color("#e4b16b")}
                            RowLayout {Layout.fillWidth:true;visible:dialog.phase==="failed" && !!dialog.connection && dialog.connection.untrusted_certificate.length>0
                                Item {Layout.fillWidth:true}
                                IconButton {objectName:"VpnTrust";symbol:"key";text:"Trust this certificate";onClicked:trustDialog.open()}
                            }
                            RowLayout {Layout.fillWidth:true;visible:!dialog.active
                                UiLabel {text:"Password";visible:dialog.kind!=="wireguard";textFormat:Text.PlainText}
                                UiTextField {id:passwordField;objectName:"VpnPassword";visible:dialog.kind!=="wireguard";echoMode:TextInput.Password;selectByMouse:true;Layout.fillWidth:true;placeholderText:dialog.hasSecret?"Kept in the vault: leave empty to use it":"";onAccepted:dialog.connectVpn()}
                                Item {visible:dialog.kind==="wireguard";Layout.fillWidth:true}
                                IconButton {objectName:"VpnConnect";symbol:"connect";text:"Connect";onClicked:dialog.connectVpn()}
                            }
                            RowLayout {Layout.fillWidth:true;visible:!dialog.active
                                UiCheckBox {id:rememberBox;objectName:"VpnRemember";visible:dialog.kind!=="wireguard";text:dialog.hasSecret?"The password is kept in the vault":"Keep the password in the vault once it connects";Layout.fillWidth:true
                                    onToggled:if(!checked && dialog.hasSecret)dialog.forgetSecret()}
                                IconButton {objectName:"VpnForgetPassword";visible:dialog.hasSecret;symbol:"delete";text:dialog.kind==="wireguard"?"Forget the keys":"Forget the password";onClicked:dialog.forgetSecret()}
                            }
                            // A question during sign-in, such as a one-time code, or a web sign-in.
                            ColumnLayout {objectName:"VpnQuestion";visible:dialog.phase==="waiting";Layout.fillWidth:true;spacing:3
                                UiLabel {text:dialog.connection && dialog.connection.prompt?dialog.connection.prompt.text:"";wrapMode:Text.WordWrap;Layout.fillWidth:true;textFormat:Text.PlainText}
                                RowLayout {Layout.fillWidth:true;visible:!!dialog.signInPage
                                    Item {Layout.fillWidth:true}
                                    IconButton {objectName:"VpnShowSignIn";symbol:"globe";text:"Show the sign-in page";onClicked:dialog.showSignIn()}
                                }
                                RowLayout {Layout.fillWidth:true;visible:!dialog.signInPage
                                    UiTextField {id:answerField;objectName:"VpnAnswerField";Layout.fillWidth:true;echoMode:dialog.connection && dialog.connection.prompt && !dialog.connection.prompt.secret?TextInput.Normal:TextInput.Password;onAccepted:dialog.answer()}
                                    IconButton {objectName:"VpnAnswer";symbol:"accept";text:"Answer";onClicked:dialog.answer()}
                                }
                            }
                            RowLayout {Layout.fillWidth:true;visible:dialog.active
                                Item {Layout.fillWidth:true}
                                IconButton {objectName:"VpnDisconnect";symbol:"disconnect";text:dialog.phase==="connected"?"Disconnect":"Cancel";enabled:dialog.phase!=="stopping";onClicked:dialog.disconnectVpn()}
                            }
                            // Connected: how programs reach the VPN.
                            ColumnLayout {visible:!!dialog.connection && dialog.connection.socks_port>0;Layout.fillWidth:true;spacing:3
                                RowLayout {Layout.fillWidth:true
                                    UiLabel {objectName:"VpnSocks";text:dialog.connection?"SOCKS5 proxy: 127.0.0.1:"+dialog.connection.socks_port:"";font.bold:true;textFormat:Text.PlainText;Layout.fillWidth:true}
                                    IconButton {objectName:"VpnCopySocks";symbol:"copy";text:"Copy";onClicked:dialog.copyRequested("127.0.0.1:"+dialog.connection.socks_port)}
                                }
                                UiLabel {objectName:"VpnDetails";wrapMode:Text.WordWrap;Layout.fillWidth:true;textFormat:Text.PlainText;color:AppStyle.Theme.color("#a8a8a8");font.pixelSize:AppStyle.Typography.px(11)
                                    text:{const c=dialog.connection;if(!c)return "";return "Gateway "+c.gateway+"; this computer is "+c.address+" in the VPN"+(c.dns.length?"; name servers "+c.dns.join(", "):"; no name servers")+(c.routes.length?"; "+c.routes.length+(c.routes.length===1?" network":" networks")+" behind it":"")+". Carried "+dialog.amount(c.sent)+" out and "+dialog.amount(c.received)+" in; "+c.open+" open now."}}
                                UiLabel {text:"Forwarded ports, for programs that cannot use SOCKS:";textFormat:Text.PlainText;font.pixelSize:AppStyle.Typography.px(11)}
                                Repeater {model:dialog.connection?dialog.connection.forwards:[]
                                    delegate:RowLayout {
                                        id:forwardRow
                                        required property var modelData
                                        Layout.fillWidth:true
                                        UiLabel {text:"127.0.0.1:"+forwardRow.modelData.port+" to "+forwardRow.modelData.target+":"+forwardRow.modelData.target_port;textFormat:Text.PlainText;Layout.fillWidth:true}
                                        IconButton {objectName:"VpnUnforward-"+forwardRow.modelData.port;symbol:"delete";text:"Remove";onClicked:dialog.unforward(forwardRow.modelData.port)}
                                    }
                                }
                                RowLayout {Layout.fillWidth:true
                                    UiTextField {id:forwardPort;objectName:"VpnForwardPort";placeholderText:"Local port";validator:IntValidator {bottom:0;top:65535}Layout.preferredWidth:90}
                                    UiLabel {text:"to";textFormat:Text.PlainText}
                                    UiTextField {id:forwardHost;objectName:"VpnForwardHost";placeholderText:"Address in the VPN";Layout.fillWidth:true}
                                    UiTextField {id:forwardTargetPort;objectName:"VpnForwardTargetPort";placeholderText:"Port";validator:IntValidator {bottom:1;top:65535}Layout.preferredWidth:70}
                                    IconButton {objectName:"VpnForwardAdd";symbol:"add";text:"Forward";enabled:forwardHost.text.trim().length>0 && forwardTargetPort.text.length>0;onClicked:dialog.forward()}
                                }
                            }
                            ListView {objectName:"VpnLog";visible:!!dialog.connection;Layout.fillWidth:true;Layout.preferredHeight:Math.min(120,contentHeight);clip:true;model:dialog.connection?dialog.connection.log.slice(-40):[]
                                onCountChanged:positionViewAtEnd()
                                delegate:UiLabel {required property var modelData;width:ListView.view.width;text:dialog.at(modelData.at)+"  "+modelData.text;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#a8a8a8");font.pixelSize:AppStyle.Typography.px(10)}
                            }
                        }
                    }
                }
            }
        }
        UiLabel {objectName:"VpnError";visible:dialog.error.length>0;text:dialog.error;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b")}
        UiLabel {objectName:"VpnNote";visible:dialog.note.length>0 && dialog.error.length===0;text:dialog.note;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#a8a8a8")}
        RowLayout {Layout.fillWidth:true
            Item {Layout.fillWidth:true}
            IconButton {symbol:"cancel";text:"Close";onClicked:dialog.close()}
        }
    }
    UiDialog {id:signInDialog;objectName:"VpnSignIn";parent:Controls.Overlay.overlay;modal:false;standardButtons:Dialog.NoButton
        x:Math.round((parent.width-width)/2);y:Math.round((parent.height-height)/2)
        width:Math.min(1100,parent.width-40);height:Math.min(840,parent.height-40)
        title:dialog.signInPage?"Sign in to "+dialog.signInPage.server:"Sign in"
        onOpened:dialog.loadSignIn()
        // Nothing of the pages is kept once this closes.
        onClosed:{signInPlace.clear();dialog.signInProblem=""}
        contentItem:ColumnLayout {spacing:AppStyle.Density.gap
            UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;font.pixelSize:AppStyle.Typography.px(11)
                text:dialog.signInPage?"Sign in on your company's page. LinXTerm reads only the page "+dialog.signInPage.server+" itself shows once you have signed in, and keeps nothing of these pages after this window closes.":""}
            Item {Layout.fillWidth:true;Layout.fillHeight:true
                WebPlace {id:signInPlace;anchors.fill:parent}
                UiLabel {objectName:"VpnSignInProblem";visible:dialog.signInProblem.length>0;anchors.left:parent.left;anchors.right:parent.right;anchors.bottom:parent.bottom
                    text:dialog.signInProblem;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#e4b16b")
                    padding:6;background:Rectangle {color:AppStyle.Theme.color("#1b1b1b")}}
            }
            RowLayout {Layout.fillWidth:true
                UiLabel {objectName:"VpnSignInAddress";Layout.fillWidth:true;elide:Text.ElideMiddle;textFormat:Text.PlainText;color:AppStyle.Theme.color("#a8a8a8");font.pixelSize:AppStyle.Typography.px(11)
                    text:dialog.signInView?String(dialog.signInView.url):""}
                IconButton {objectName:"VpnSignInCancel";symbol:"cancel";text:"Cancel sign-in";onClicked:dialog.cancelSignIn()}
                IconButton {objectName:"VpnSignInHide";symbol:"close";text:"Close";onClicked:signInDialog.close()}
            }
        }
        Connections {
            target:signInPlace.item;ignoreUnknownSignals:true
            function onSeen(address,page){const r=dialog.call("vpn_answer_page",{id:dialog.signInFor,url:address,html:page});if(!r.ok)dialog.signInProblem=r.error}
            function onProblem(text){dialog.signInProblem=text}
        }
    }
    UiFileDialog {id:wgPicker;title:"A WireGuard configuration";nameFilters:["WireGuard configuration (*.conf)","All files (*)"]
        onAccepted:dialog.importWireguard(toPath(selectedFile))}
    UiDialog {id:removeDialog;anchors.centerIn:parent;modal:true;width:Math.min(420,parent.width-40);title:"Remove this VPN?";standardButtons:Dialog.Yes|Dialog.No
        UiLabel {text:dialog.chosen?"Remove the VPN \""+dialog.chosen.name+"\"? Sessions set to go through it will stop working.":"";width:380;wrapMode:Text.WordWrap;textFormat:Text.PlainText}
        onAccepted:dialog.remove()
    }
    UiDialog {id:trustDialog;objectName:"VpnTrustDialog";anchors.centerIn:parent;modal:true;width:Math.min(520,parent.width-40);title:"Trust this certificate?";standardButtons:Dialog.Yes|Dialog.No;enterAccepts:false
        UiLabel {width:480;wrapMode:Text.WrapAnywhere;textFormat:Text.PlainText
            text:dialog.connection?"This computer does not trust the certificate the VPN showed. Trust it for this VPN only if whoever runs the VPN confirms this fingerprint:\n\n"+dialog.connection.untrusted_certificate:""}
        onAccepted:dialog.trust()
    }
}
