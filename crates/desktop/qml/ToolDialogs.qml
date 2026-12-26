import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs as NativeDialogs
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Local servers, the network utilities and comparing files, from the Tools panel.
Item {
    id:tools
    property var controller
    function act(name,values){return controller.action("localtool_"+name,values||{})}
    function show(kind){
        if(kind==="servers"){serversDialog.refresh();serversDialog.open()}
        else if(kind==="scanners"){scanner.problem="";scanner.open()}
        else if(kind==="compare"){compareDialog.open()}
        else if(kind==="ports"){portsDialog.refresh();portsDialog.open()}
        else if(kind==="viewer"){viewerDialog.problem="";viewerDialog.open()}
        else if(kind==="texteditor"){textEditor.problem="";textEditor.open()}
        else if(kind==="hexeditor"){hexEditor.problem="";hexEditor.open()}
        else if(kind==="certificate"){certificateDialog.problem="";certificateDialog.open()}
        else if(kind==="subnet"){subnetDialog.problem="";subnetDialog.open()}
    }
    component Row2: RowLayout {Layout.fillWidth:true;spacing:AppStyle.Density.gap}
    component Note: UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#aaaaaa");font.pixelSize:AppStyle.Typography.px(10)}
    component Problem: UiLabel {visible:text.length>0;Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#ff9a8a")}
    component ServerBlock: ColumnLayout {
        id:block
        property string kind
        property string title
        property int defaultPort
        readonly property var running:serversDialog.servers.find(s=>s.kind===kind)||null
        property string problem:""
        Layout.fillWidth:true;spacing:2
        readonly property alias portField:port
        readonly property alias passwordField:secret
        readonly property alias userField:account
        readonly property bool signsIn:kind==="ssh" || kind==="telnet"
        function start(){
            const answer=tools.act("server_start",{kind:kind,folder:folder.text,port:parseInt(port.text)||0,everyone:everyone.checked,allow_write:writing.checked,password:secret.text,user:account.text,shell:shell.checked})
            problem=answer.ok?"":answer.error;serversDialog.refresh();if(answer.ok)port.text=String(answer.value.port)
        }
        UiLabel {text:block.title;font.bold:true;textFormat:Text.PlainText}
        Row2 {
            UiTextField {id:folder;visible:block.kind!=="telnet";Layout.fillWidth:true;selectByMouse:true;enabled:!block.running;placeholderText:block.kind==="ssh"?"Folder for SFTP":"Folder to serve"}
            IconButton {visible:block.kind!=="telnet";symbol:"folder";text:"Browse…";enabled:!block.running;onClicked:{folderPicker.target=folder;folderPicker.open()}}
            UiLabel {visible:block.kind==="telnet";Layout.fillWidth:true;textFormat:Text.PlainText;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#e4b16b");text:"Not encrypted: the password and everything typed cross the network as plain text."}
            UiTextField {id:port;Layout.preferredWidth:70;enabled:!block.running;text:String(block.defaultPort);validator:IntValidator {bottom:1;top:65535}}
        }
        Row2 {
            UiCheckBox {id:everyone;enabled:!block.running;text:"Reachable from other computers"}
            UiCheckBox {id:writing;visible:block.kind==="tftp" || block.kind==="ftp" || block.kind==="ssh";enabled:!block.running;text:"Accept files"}
            UiCheckBox {id:shell;visible:block.kind==="ssh";enabled:!block.running;text:"Shell on this computer"}
            Item {Layout.fillWidth:true}
            IconButton {symbol:block.running?"stop":"connect";text:block.running?"Stop":"Start";onClicked:{if(block.running){tools.act("server_stop",{kind:block.kind});serversDialog.refresh()}else block.start()}}
        }
        Row2 {
            visible:block.kind==="ftp" || block.signsIn
            UiTextField {id:account;visible:block.signsIn;Layout.preferredWidth:140;enabled:!block.running;selectByMouse:true;placeholderText:"Account name"}
            UiTextField {id:secret;objectName:"Local"+block.title+"Password";Layout.fillWidth:true;enabled:!block.running;echoMode:TextInput.Password
                placeholderText:block.signsIn?"Password, at least 8 characters":writing.checked?"Password, needed to accept files":"Password (optional; without one, anyone may read)"}
        }
        Problem {text:block.problem}
        Note {visible:!!block.running;text:block.running?"Running on port "+block.running.port+(block.running.fingerprint?". Host key "+block.running.fingerprint:"")+(block.running.log.length?". Last: "+block.running.log[block.running.log.length-1]:"."):""}
    }
    UiFolderDialog {id:folderPicker;property var target:null;onAccepted:if(target)target.text=tools.controller.sessionManager.local_file_path(selectedFolder.toString())}
    UiFileDialog {id:filePicker;property var target:null;fileMode:NativeDialogs.FileDialog.OpenFile;onAccepted:if(target)target.text=tools.controller.sessionManager.local_file_path(selectedFile.toString())}
    UiDialog {
        id:serversDialog;objectName:"LocalServersDialog";parent:tools.controller.contentItem;anchors.centerIn:parent;modal:false;closePolicy:Popup.CloseOnEscape;width:Math.min(620,parent.width-40);title:"Local servers"
        property var servers:[]
        function refresh(){const answer=tools.act("server_status");servers=answer.ok?answer.value.servers:[]}
        Timer {interval:1000;repeat:true;running:serversDialog.visible;onTriggered:serversDialog.refresh()}
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            Note {text:"Each runs until you stop it or close LinXTerm, for this computer alone unless you tick Reachable from other computers. HTTP and TFTP ask for no password: anyone who can reach the port can read the folder. FTP asks for the password you set here, and accepts files only with one. SSH is encrypted: SFTP into its folder, and a shell on this computer as your account only if you tick it; it runs no commands for clients and forwards nothing. Telnet is not encrypted and always gives a shell. Passwords are not saved."}
            ScrollView {
                Layout.fillWidth:true;Layout.preferredHeight:Math.min(contentHeight,(tools.controller.contentItem?tools.controller.contentItem.height:700)-200);clip:true;contentWidth:availableWidth
                ColumnLayout {
                    width:parent.width;spacing:AppStyle.Density.gap
                    ServerBlock {id:httpServer;kind:"http";title:"HTTP";defaultPort:8080}
                    ServerBlock {id:ftpServer;kind:"ftp";title:"FTP";defaultPort:2121}
                    ServerBlock {id:tftpServer;kind:"tftp";title:"TFTP";defaultPort:69}
                    ServerBlock {id:sshServer;kind:"ssh";title:"SSH and SFTP";defaultPort:2222}
                    ServerBlock {id:telnetServer;kind:"telnet";title:"Telnet";defaultPort:2323}
                }
            }
            RowLayout {Layout.alignment:Qt.AlignRight;IconButton {symbol:"close";text:"Close";onClicked:serversDialog.close()}}
        }
    }
    // The ports this computer listens on, with the program behind each, read by LinXTerm itself.
    UiDialog {
        id:portsDialog;objectName:"ListeningPortsDialog";parent:tools.controller.contentItem;anchors.centerIn:parent;modal:false;closePolicy:Popup.CloseOnEscape
        width:Math.min(720,parent.width-40);height:Math.min(560,parent.height-40);title:"Listening ports"
        property var listeners:[]
        property bool complete:true
        property string problem:""
        readonly property var shown:listeners.filter(l=>!portFilter.text.length || (l.protocol+" "+l.address+" "+l.port+" "+(l.program||"")+" "+(l.pid||"")).toLowerCase().indexOf(portFilter.text.toLowerCase())>=0)
        function refresh(){const answer=tools.act("listening");problem=answer.ok?"":answer.error;listeners=answer.ok?answer.value.listeners:[];complete=!answer.ok || answer.value.complete;return answer}
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            Row2 {UiTextField {id:portFilter;objectName:"ListeningFilter";Layout.fillWidth:true;selectByMouse:true;placeholderText:"Filter by port, address or program"} IconButton {symbol:"refresh";text:"Refresh";onClicked:portsDialog.refresh()}}
            Note {text:portsDialog.listeners.length+" ports: TCP listening and UDP bound. A program is named where this account may see it."+(portsDialog.complete?"":" macOS may leave out the ports of other accounts and of the system.")}
            Problem {text:portsDialog.problem}
            ListView {
                id:portList;objectName:"ListeningList";Layout.fillWidth:true;Layout.fillHeight:true;clip:true;model:portsDialog.shown
                ScrollBar.vertical:ScrollBar {}
                delegate:Rectangle {
                    required property var modelData
                    required property int index
                    width:portList.width-12;height:AppStyle.Density.rowHeight+2;color:index%2?AppStyle.Theme.color("#222222"):"transparent"
                    RowLayout {anchors.fill:parent;anchors.leftMargin:4;spacing:8
                        UiLabel {textFormat:Text.PlainText;text:modelData.protocol.toUpperCase();Layout.preferredWidth:40}
                        UiLabel {textFormat:Text.PlainText;text:String(modelData.port);Layout.preferredWidth:60;horizontalAlignment:Text.AlignRight}
                        UiLabel {textFormat:Text.PlainText;text:modelData.address;Layout.preferredWidth:180;elide:Text.ElideRight}
                        UiLabel {textFormat:Text.PlainText;text:(modelData.program||"—")+(modelData.pid!==undefined?" ("+modelData.pid+")":"");Layout.fillWidth:true;elide:Text.ElideRight}
                    }
                }
            }
            RowLayout {Layout.alignment:Qt.AlignRight;IconButton {symbol:"close";text:"Close";onClicked:portsDialog.close()}}
        }
    }
    // A file on this computer as text, as a picture or as hex.
    UiDialog {
        id:viewerDialog;objectName:"FileViewerDialog";parent:tools.controller.contentItem;anchors.centerIn:parent;modal:false;closePolicy:Popup.CloseOnEscape
        width:Math.min(860,parent.width-40);height:Math.min(640,parent.height-40);title:"File viewer"
        property var view:null
        property string problem:""
        property int page:0
        property string shownPath:""
        readonly property alias pathField:viewerPath
        function load(offset){
            const answer=tools.act("view",{path:viewerPath.text,offset:offset||0});problem=answer.ok?"":answer.error
            if(!answer.ok){view=null;return answer}
            const first=!view || offset===undefined;view=answer.value;shownPath=viewerPath.text.trim()
            if(first)page=view.picture?1:view.text!==undefined?0:2
            return answer
        }
        function size(n){const u=["bytes","KiB","MiB","GiB"];let i=0;while(n>=1024 && i<3){n/=1024;i++}return (i?n.toFixed(1):n)+" "+u[i]}
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            Row2 {
                UiTextField {id:viewerPath;objectName:"ViewerPath";Layout.fillWidth:true;selectByMouse:true;placeholderText:"A file on this computer";onAccepted:viewerDialog.load()}
                IconButton {symbol:"folder";text:"Browse…";onClicked:{filePicker.target=viewerPath;filePicker.open()}}
                IconButton {objectName:"ViewerOpen";symbol:"view";text:"Show";onClicked:viewerDialog.load()}
            }
            Problem {text:viewerDialog.problem}
            TabBar {
                visible:!!viewerDialog.view;Layout.fillWidth:true;currentIndex:viewerDialog.page;onCurrentIndexChanged:viewerDialog.page=currentIndex
                TabButton {text:"Text";enabled:!!viewerDialog.view && viewerDialog.view.text!==undefined}
                TabButton {text:"Picture";enabled:!!viewerDialog.view && viewerDialog.view.picture}
                TabButton {text:"Hex"}
            }
            ScrollView {
                visible:!!viewerDialog.view && viewerDialog.page===0;Layout.fillWidth:true;Layout.fillHeight:true;clip:true
                TextArea {objectName:"ViewerText";readOnly:true;selectByMouse:true;textFormat:TextEdit.PlainText;wrapMode:TextEdit.NoWrap;font.family:Qt.platform.os==="windows"?"Consolas":"monospace";text:viewerDialog.view && viewerDialog.view.text!==undefined?viewerDialog.view.text:""}
            }
            Image {
                objectName:"ViewerPicture";visible:!!viewerDialog.view && viewerDialog.page===1;Layout.fillWidth:true;Layout.fillHeight:true;fillMode:Image.PreserveAspectFit;asynchronous:true;cache:false
                source:viewerDialog.view && viewerDialog.view.picture && viewerDialog.page===1?filePicker.toUrl(viewerDialog.shownPath):""
            }
            ScrollView {
                visible:!!viewerDialog.view && viewerDialog.page===2;Layout.fillWidth:true;Layout.fillHeight:true;clip:true
                TextArea {objectName:"ViewerHex";readOnly:true;selectByMouse:true;textFormat:TextEdit.PlainText;wrapMode:TextEdit.NoWrap;font.family:Qt.platform.os==="windows"?"Consolas":"monospace";text:viewerDialog.view?viewerDialog.view.hex:""}
            }
            Row2 {
                visible:!!viewerDialog.view && viewerDialog.page===2
                IconButton {symbol:"back";text:"Earlier";enabled:!!viewerDialog.view && viewerDialog.view.offset>0;onClicked:viewerDialog.load(Math.max(0,viewerDialog.view.offset-16384))}
                IconButton {symbol:"forward";text:"Later";enabled:!!viewerDialog.view && viewerDialog.view.offset+16384<viewerDialog.view.size;onClicked:viewerDialog.load(viewerDialog.view.offset+16384)}
                Note {text:viewerDialog.view?"From byte "+viewerDialog.view.offset+" of "+viewerDialog.size(viewerDialog.view.size):""}
            }
            RowLayout {Layout.alignment:Qt.AlignRight;IconButton {symbol:"close";text:"Close";onClicked:viewerDialog.close()}}
        }
    }
    UiDialog {
        id:scanner;objectName:"NetworkToolsDialog";parent:tools.controller.contentItem;anchors.centerIn:parent;modal:false;closePolicy:Popup.CloseOnEscape;width:Math.min(560,parent.width-40);title:"Network tools"
        property var state:({})
        property var addresses:[]
        property string problem:""
        readonly property var hostField:scanHost
        // Normal builds verify the ports a person names; only a build with the full port scan takes ranges.
        property bool fullScan:false
        readonly property bool busy:scanTimer.running
        onAboutToShow:{const mode=tools.act("scan_mode");fullScan=mode.ok&&mode.value.full===true}
        function begin(){const answer=tools.act("scan_start",{host:scanHost.text,ports:scanPorts.text});problem=answer.ok?"":answer.error;if(answer.ok){scanner.state={};scanTimer.start()}}
        function poll(){const answer=tools.act("scan_status");if(answer.ok){state=answer.value;if(answer.value.done)scanTimer.stop()}}
        function find(){const answer=tools.act("lookup",{name:scanHost.text});problem=answer.ok?"":answer.error;addresses=answer.ok?answer.value.addresses:[]}
        property string woke:""
        // Ping and trace route open a tab running this computer's own program.
        function run(kind){const answer=tools.act(kind,{host:scanHost.text});problem=answer.ok?"":answer.error;if(answer.ok)scanner.close();return answer}
        function wake(){const answer=tools.act("wake",{mac:wakeMac.text,target:wakeTarget.text,port:parseInt(wakePort.text)||9});problem=answer.ok?"":answer.error;woke=answer.ok?answer.value.said:"";return answer}
        onClosed:{tools.act("scan_stop");scanTimer.stop()}
        Timer {id:scanTimer;interval:200;repeat:true;onTriggered:scanner.poll()}
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            Row2 {UiTextField {id:scanHost;Layout.fillWidth:true;selectByMouse:true;placeholderText:"Host name or address"} IconButton {symbol:"find";text:"Look up";onClicked:scanner.find()}}
            Row2 {Item {Layout.fillWidth:true} IconButton {objectName:"NetworkPing";symbol:"network";text:"Ping";onClicked:scanner.run("ping")} IconButton {objectName:"NetworkTrace";symbol:"tunnel";text:"Trace route";onClicked:scanner.run("trace")}}
            Note {visible:scanner.addresses.length>0;text:scanner.addresses.join("   ")}
            Row2 {UiTextField {id:scanPorts;Layout.fillWidth:true;selectByMouse:true;text:"22,80,443,3389,5900"} IconButton {symbol:scanTimer.running?"stop":"connect";text:scanTimer.running?"Stop":(scanner.fullScan?"Scan ports":"Verify ports");onClicked:{if(scanTimer.running)tools.act("scan_stop");else scanner.begin()}}}
            Note {text:scanner.fullScan?"Ports or ranges, such as 22, 443, 8000-8100. Scan only systems you are responsible for.":"The ports to check, such as 22, 443, 3389 (up to 32). Check only systems you are responsible for."}
            UiLabel {text:"Wake on LAN";font.bold:true;textFormat:Text.PlainText}
            Row2 {
                UiTextField {id:wakeMac;objectName:"WakeMac";Layout.fillWidth:true;selectByMouse:true;placeholderText:"MAC address, such as 00:11:22:33:44:55"}
                UiTextField {id:wakeTarget;Layout.preferredWidth:130;selectByMouse:true;placeholderText:"Broadcast (all)"}
                UiTextField {id:wakePort;Layout.preferredWidth:50;selectByMouse:true;text:"9";validator:IntValidator {bottom:1;top:65535}}
                IconButton {symbol:"connect";text:"Wake";onClicked:scanner.wake()}
            }
            Note {visible:scanner.woke.length>0;text:scanner.woke}
            Problem {text:scanner.problem}
            UiLabel {visible:(scanner.state.total||0)>0;Layout.fillWidth:true;textFormat:Text.PlainText;wrapMode:Text.WordWrap;text:"Tried "+(scanner.state.tried||0)+" of "+(scanner.state.total||0)+". Open: "+((scanner.state.open||[]).join(", ")||"none so far")}
            RowLayout {Layout.alignment:Qt.AlignRight;IconButton {symbol:"close";text:"Close";onClicked:scanner.close()}}
        }
    }
    UiDialog {
        id:compareDialog;objectName:"CompareDialog";parent:tools.controller.contentItem;anchors.centerIn:parent;modal:false;closePolicy:Popup.CloseOnEscape;width:Math.min(900,parent.width-40);height:Math.min(640,parent.height-40);title:"Compare two text files"
        property var lines:[]
        property string problem:""
        property string summary:""
        function run(){const answer=tools.act("compare",{left:leftPath.text,right:rightPath.text});problem=answer.ok?"":answer.error;lines=answer.ok?answer.value.lines:[];summary=answer.ok?(answer.value.changed?answer.value.changed+" lines differ.":"The files are the same."):""}
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            Row2 {UiTextField {id:leftPath;Layout.fillWidth:true;selectByMouse:true;placeholderText:"First file"} IconButton {symbol:"folder";text:"Browse…";onClicked:{filePicker.target=leftPath;filePicker.open()}}}
            Row2 {UiTextField {id:rightPath;Layout.fillWidth:true;selectByMouse:true;placeholderText:"Second file"} IconButton {symbol:"folder";text:"Browse…";onClicked:{filePicker.target=rightPath;filePicker.open()}} IconButton {symbol:"view";text:"Compare";onClicked:compareDialog.run()}}
            Problem {text:compareDialog.problem}
            UiLabel {visible:text.length>0;textFormat:Text.PlainText;text:compareDialog.summary}
            ListView {
                Layout.fillWidth:true;Layout.fillHeight:true;clip:true;model:compareDialog.lines;boundsBehavior:Flickable.StopAtBounds
                delegate:Rectangle {
                    required property var modelData
                    width:ListView.view.width;height:AppStyle.Density.rowHeight-4
                    color:modelData.kind==="left"?AppStyle.Theme.color("#4a2626"):modelData.kind==="right"?AppStyle.Theme.color("#25452c"):"transparent"
                    RowLayout {
                        anchors.fill:parent;spacing:6
                        UiLabel {Layout.preferredWidth:44;horizontalAlignment:Text.AlignRight;color:AppStyle.Theme.color("#888888");textFormat:Text.PlainText;text:parent.parent.modelData.left||""}
                        UiLabel {Layout.preferredWidth:44;horizontalAlignment:Text.AlignRight;color:AppStyle.Theme.color("#888888");textFormat:Text.PlainText;text:parent.parent.modelData.right||""}
                        UiLabel {Layout.fillWidth:true;elide:Text.ElideRight;textFormat:Text.PlainText;font.family:"monospace";text:parent.parent.modelData.text}
                    }
                }
                ScrollBar.vertical:ScrollBar {}
            }
            RowLayout {Layout.alignment:Qt.AlignRight;IconButton {symbol:"close";text:"Close";onClicked:compareDialog.close()}}
        }
    }
    // A text file on this computer, in its own encoding and line endings.
    UiDialog {
        id:textEditor;objectName:"TextEditorDialog";parent:tools.controller.contentItem;anchors.centerIn:parent;modal:false;closePolicy:Popup.NoAutoClose
        width:Math.min(900,parent.width-40);height:Math.min(680,parent.height-40);title:"Text editor"
        property var file:null
        property string problem:""
        property string said:""
        readonly property bool dirty:!!file && editorText.text!==file.text
        readonly property alias pathField:textPath
        // The file the text belongs to, whatever is typed in the path since.
        property string openPath:""
        property bool warned:false
        onDirtyChanged:warned=false
        function load(encoding){
            if(dirty && !warned){warned=true;problem="The changes to "+openPath+" are not saved. Save them, or press Open again to lose them.";return {ok:false,error:problem}}
            const answer=tools.act("text_open",{path:textPath.text,encoding:encoding||""});problem=answer.ok?"":answer.error;said=""
            if(!answer.ok)return answer
            openPath=textPath.text.trim();warned=false
            file=answer.value;editorText.text=file.text;crlf.checked=file.line_ending==="crlf";bom.checked=file.bom
            return answer
        }
        function save(){
            const answer=tools.act("text_save",{path:openPath,text:editorText.text,version:file?file.version:"",encoding:file?file.encoding:"utf-8",line_ending:crlf.checked?"crlf":"lf",bom:bom.checked})
            problem=answer.ok?"":answer.error
            if(answer.ok){const next=Object.assign({},file);next.text=editorText.text;next.version=answer.value.version;file=next;warned=false;said="Saved to "+openPath+"."}
            return answer
        }
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            Row2 {
                UiTextField {id:textPath;objectName:"TextEditorPath";Layout.fillWidth:true;selectByMouse:true;placeholderText:"A file on this computer";onAccepted:textEditor.load()}
                IconButton {symbol:"folder";text:"Browse…";onClicked:{filePicker.target=textPath;filePicker.open()}}
                IconButton {objectName:"TextEditorOpen";symbol:"view";text:"Open";onClicked:textEditor.load()}
            }
            Problem {text:textEditor.problem}
            Note {visible:!!textEditor.file;text:textEditor.file?textEditor.file.encoding_name+(textEditor.file.guessed?" (a guess)":"")+(textEditor.file.mixed?"; its line endings were mixed and are written as chosen":"")+(textEditor.said?" · "+textEditor.said:""):""}
            ScrollView {
                Layout.fillWidth:true;Layout.fillHeight:true;clip:true;enabled:!!textEditor.file
                TextArea {id:editorText;objectName:"TextEditorText";selectByMouse:true;textFormat:TextEdit.PlainText;wrapMode:TextEdit.NoWrap;font.family:Qt.platform.os==="windows"?"Consolas":"monospace"}
            }
            Row2 {
                UiCheckBox {id:crlf;objectName:"TextEditorCrlf";text:"Windows line endings (CRLF)";enabled:!!textEditor.file}
                UiCheckBox {id:bom;objectName:"TextEditorBom";text:"Byte order mark";enabled:!!textEditor.file}
                Item {Layout.fillWidth:true}
                IconButton {objectName:"TextEditorSave";symbol:"accept";text:"Save";enabled:!!textEditor.file;onClicked:textEditor.save()}
                IconButton {symbol:"close";text:textEditor.dirty?"Close without saving":"Close";onClicked:textEditor.close()}
            }
        }
    }
    // Bytes of a file on this computer, replaced in place and saved together.
    UiDialog {
        id:hexEditor;objectName:"HexEditorDialog";parent:tools.controller.contentItem;anchors.centerIn:parent;modal:false;closePolicy:Popup.NoAutoClose
        width:Math.min(900,parent.width-40);height:Math.min(680,parent.height-40);title:"Hex editor"
        property var file:null
        property var page:null
        property var changes:[]
        property string problem:""
        property string said:""
        readonly property alias pathField:hexPath
        // The file the changes belong to, whatever is typed in the path since.
        property string openPath:""
        property bool warned:false
        onChangesChanged:warned=false
        function load(offset){
            if(changes.length && hexPath.text.trim()!==openPath && !warned){warned=true;problem="The changes to "+openPath+" are not saved. Save them, or press Open again to lose them.";return {ok:false,error:problem}}
            const opened=tools.act("hex_open",{path:hexPath.text});problem=opened.ok?"":opened.error;said=""
            if(!opened.ok){file=null;page=null;return opened}
            if(!file || file.version!==opened.value.version || hexPath.text.trim()!==openPath)changes=[]
            file=opened.value;openPath=hexPath.text.trim()
            const answer=tools.act("view",{path:hexPath.text,offset:offset||0});if(answer.ok)page=answer.value;else problem=answer.error
            return answer
        }
        function offsetOf(text){const t=text.trim();return /^0x[0-9a-f]+$/i.test(t)?parseInt(t,16):/^\d+$/.test(t)?parseInt(t,10):-1}
        function change(){
            if(!file){problem="Open a file first.";return {ok:false}}
            const at=offsetOf(hexOffset.text)
            if(at<0){problem="Give the offset as a number, or in hex with 0x.";return {ok:false}}
            const parsed=tools.act("hex_parse",{text:hexBytes.text})
            if(!parsed.ok){problem=parsed.error;return parsed}
            if(at+parsed.value.bytes.length>file.size){problem="Those bytes go past the end of the file, which has "+file.size+" bytes.";return {ok:false}}
            const next=changes.filter(c=>c[0]<at || c[0]>=at+parsed.value.bytes.length)
            parsed.value.bytes.forEach((b,i)=>next.push([at+i,b]))
            changes=next.sort((a,b)=>a[0]-b[0]);problem="";return {ok:true}
        }
        function save(){
            const answer=tools.act("hex_save",{path:openPath,version:file?file.version:"",changes:changes})
            problem=answer.ok?"":answer.error
            if(answer.ok){changes=[];hexPath.text=openPath;load(page?page.offset:0);said="Saved."}
            return answer
        }
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            Row2 {
                UiTextField {id:hexPath;objectName:"HexEditorPath";Layout.fillWidth:true;selectByMouse:true;placeholderText:"A file on this computer, up to 64 MiB";onAccepted:hexEditor.load()}
                IconButton {symbol:"folder";text:"Browse…";onClicked:{filePicker.target=hexPath;filePicker.open()}}
                IconButton {objectName:"HexEditorOpen";symbol:"view";text:"Open";onClicked:hexEditor.load()}
            }
            Problem {text:hexEditor.problem}
            ScrollView {
                Layout.fillWidth:true;Layout.fillHeight:true;clip:true
                TextArea {objectName:"HexEditorView";readOnly:true;selectByMouse:true;textFormat:TextEdit.PlainText;wrapMode:TextEdit.NoWrap;font.family:Qt.platform.os==="windows"?"Consolas":"monospace";text:hexEditor.page?hexEditor.page.hex:""}
            }
            Row2 {
                visible:!!hexEditor.page
                IconButton {symbol:"back";text:"Earlier";enabled:!!hexEditor.page && hexEditor.page.offset>0;onClicked:hexEditor.load(Math.max(0,hexEditor.page.offset-16384))}
                IconButton {symbol:"forward";text:"Later";enabled:!!hexEditor.page && hexEditor.page.offset+16384<hexEditor.page.size;onClicked:hexEditor.load(hexEditor.page.offset+16384)}
                Note {text:hexEditor.page?"From byte "+hexEditor.page.offset+" of "+hexEditor.page.size+(hexEditor.said?" · "+hexEditor.said:""):""}
            }
            Row2 {
                UiLabel {text:"At byte"}
                UiTextField {id:hexOffset;objectName:"HexEditorOffset";Layout.preferredWidth:110;placeholderText:"0x10 or 16"}
                UiLabel {text:"write"}
                UiTextField {id:hexBytes;objectName:"HexEditorBytes";Layout.fillWidth:true;placeholderText:"Bytes in hex, such as 41 0a ff"}
                IconButton {objectName:"HexEditorChange";symbol:"edit";text:"Change";enabled:!!hexEditor.file;onClicked:hexEditor.change()}
            }
            Note {text:hexEditor.changes.length?hexEditor.changes.length+(hexEditor.changes.length===1?" byte changes":" bytes change")+" when you save: "+hexEditor.changes.slice(0,8).map(c=>c[0]+"="+("0"+c[1].toString(16)).slice(-2)).join(", ")+(hexEditor.changes.length>8?"…":""):"Bytes are replaced, never added or removed, and only saved together."}
            Row2 {
                Item {Layout.fillWidth:true}
                IconButton {objectName:"HexEditorSave";symbol:"accept";text:"Save";enabled:hexEditor.changes.length>0;onClicked:hexEditor.save()}
                IconButton {symbol:"undo";text:"Forget the changes";enabled:hexEditor.changes.length>0;onClicked:hexEditor.changes=[]}
                IconButton {symbol:"close";text:"Close";onClicked:hexEditor.close()}
            }
        }
    }
    // A server's TLS certificate: who it names, who vouches for it, and how long it lasts.
    UiDialog {
        id:certificateDialog;objectName:"CertificateDialog";parent:tools.controller.contentItem;anchors.centerIn:parent;modal:false;closePolicy:Popup.CloseOnEscape
        width:Math.min(760,parent.width-40);height:Math.min(600,parent.height-40);title:"Certificate check"
        property var check:null
        property string problem:""
        readonly property bool busy:certTimer.running
        readonly property alias hostField:certHost
        readonly property alias portField:certPort
        function begin(){
            check=null
            const answer=tools.act("cert_start",{host:certHost.text,port:parseInt(certPort.text)||443});problem=answer.ok?"":answer.error
            if(answer.ok)certTimer.start();return answer
        }
        function poll(){const answer=tools.act("cert_status");if(!answer.ok){problem=answer.error;certTimer.stop();return}if(answer.value.done){check=answer.value.check;certTimer.stop()}}
        Timer {id:certTimer;interval:300;repeat:true;onTriggered:certificateDialog.poll()}
        function describe(c,i){return (i===0?"The server's certificate":"Certificate "+(i+1)+", vouching for the one before")+"\n  Subject: "+c.subject+"\n  Issuer: "+c.issuer+(c.names.length?"\n  Names: "+c.names.join(", "):"")+"\n  Valid from "+c.not_before+" to "+c.not_after+" ("+(c.days_left<0?"expired "+(-c.days_left)+" days ago":c.days_left+" days left")+")\n  SHA-256: "+c.sha256}
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            Row2 {
                UiTextField {id:certHost;objectName:"CertificateHost";Layout.fillWidth:true;placeholderText:"Host name or address";onAccepted:certificateDialog.begin()}
                UiTextField {id:certPort;objectName:"CertificatePort";Layout.preferredWidth:70;text:"443";validator:IntValidator {bottom:1;top:65535}}
                IconButton {objectName:"CertificateCheck";symbol:"key";text:certificateDialog.busy?"Checking…":"Check";enabled:!certificateDialog.busy;onClicked:certificateDialog.begin()}
            }
            Note {text:"LinXTerm connects to the server, reads the certificates it sends in the handshake and closes the connection; nothing else is sent."}
            Problem {text:certificateDialog.problem}
            UiLabel {visible:!!certificateDialog.check;Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:certificateDialog.check && certificateDialog.check.trusted?AppStyle.Theme.color("#86d39b"):AppStyle.Theme.color("#ff9a8a")
                text:!certificateDialog.check?"":certificateDialog.check.trusted?"Trusted: this computer's authorities vouch for it under "+certificateDialog.check.host+".":"Not trusted: "+certificateDialog.check.problem}
            ScrollView {
                Layout.fillWidth:true;Layout.fillHeight:true;clip:true;visible:!!certificateDialog.check
                TextArea {objectName:"CertificateText";readOnly:true;selectByMouse:true;textFormat:TextEdit.PlainText;wrapMode:TextEdit.Wrap
                    text:certificateDialog.check?certificateDialog.check.protocol+", "+certificateDialog.check.cipher+"\n\n"+certificateDialog.check.chain.map((c,i)=>certificateDialog.describe(c,i)).join("\n\n"):""}
            }
            RowLayout {Layout.alignment:Qt.AlignRight;IconButton {symbol:"close";text:"Close";onClicked:certificateDialog.close()}}
        }
    }
    // A network from an address and its prefix or mask.
    UiDialog {
        id:subnetDialog;objectName:"SubnetDialog";parent:tools.controller.contentItem;anchors.centerIn:parent;modal:false;closePolicy:Popup.CloseOnEscape;width:Math.min(560,parent.width-40);title:"Subnet calculator"
        property var network:null
        property string problem:""
        readonly property alias field:subnetText
        function calculate(){const answer=tools.act("subnet",{text:subnetText.text});problem=answer.ok?"":answer.error;network=answer.ok?answer.value:null;return answer}
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            Row2 {
                UiTextField {id:subnetText;objectName:"SubnetText";Layout.fillWidth:true;placeholderText:"192.168.1.10/24, 10.0.0.1 255.255.0.0 or 2001:db8::1/64";onAccepted:subnetDialog.calculate()}
                IconButton {objectName:"SubnetCalculate";symbol:"accept";text:"Calculate";onClicked:subnetDialog.calculate()}
            }
            Problem {text:subnetDialog.problem}
            GridLayout {
                visible:!!subnetDialog.network;columns:2;columnSpacing:14
                Repeater {
                    model:subnetDialog.network?[["Network",subnetDialog.network.network+"/"+subnetDialog.network.prefix]].concat(subnetDialog.network.netmask?[["Netmask",subnetDialog.network.netmask],["Wildcard",subnetDialog.network.wildcard]]:[]).concat(subnetDialog.network.broadcast?[["Broadcast",subnetDialog.network.broadcast]]:[]).concat([["First address",subnetDialog.network.first_host],["Last address",subnetDialog.network.last_host],["Addresses for hosts",subnetDialog.network.hosts]]):[]
                    delegate:UiLabel {required property var modelData;required property int index;text:modelData[0]+":  "+modelData[1];textFormat:Text.PlainText;Layout.columnSpan:2}
                }
            }
            RowLayout {Layout.alignment:Qt.AlignRight;IconButton {symbol:"close";text:"Close";onClicked:subnetDialog.close()}}
        }
    }
}
