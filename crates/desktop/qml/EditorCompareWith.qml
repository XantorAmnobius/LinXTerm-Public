import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Which remote file the editor's text is compared with: one of the connections whose files
// are open in a file panel, and a file there. The same path is offered first, for one file on two servers.
UiDialog {
    id:dialog
    required property var editor
    property var places:[]
    property string folder:""
    property var entries:[]
    property string problem:""
    readonly property string target:places.length?places[Math.max(0,where.currentIndex)].tab:""
    parent:Controls.Overlay.overlay;modal:true;anchors.centerIn:parent;width:Math.min(640,parent.width-40);height:Math.min(520,parent.height-40)
    title:"Compare with a remote file";standardButtons:Dialog.NoButton
    function act(command,payload){return JSON.parse(editor.manager.sftp_action(command,JSON.stringify(Object.assign({id:target},payload)),""))}
    function show(){
        const r=JSON.parse(editor.manager.action("editor_places","{}"))
        places=r.ok?r.value:[]
        // Another system than the file's own first, as that is what is mostly wanted.
        const other=places.findIndex(p=>p.tab!==editor.target)
        where.currentIndex=other>=0?other:0
        path.text=editor.path;look();open();path.forceActiveFocus();path.selectAll()
    }
    /// The folder this connection's file panel shows.
    function look(){
        problem=places.length?"":"No file panel is connected. Connect one first, or choose a file on this computer."
        const s=places.length?act("status",{}):{}
        folder=s.ok?String(s.path || ""):"";entries=s.ok?(s.entries || []).filter(e=>e.kind==="file" || e.kind==="link"):[]
        Qt.callLater(function(){files.currentIndex=dialog.entries.findIndex(e=>dialog.join(dialog.folder,e.name)===path.text)})
    }
    function join(base,name){return (base==="/"?"":base.replace(/\/+$/,""))+"/"+name}
    function go(){
        const wanted=path.text.trim()
        if(!target.length || !wanted.length)return
        if(target===editor.target && wanted===editor.path){close();editor.comparison.showServer();return}
        close();editor.comparison.showRemote(target,wanted)
    }
    contentItem:ColumnLayout {
        spacing:AppStyle.Density.gap
        RowLayout {
            Layout.fillWidth:true;spacing:AppStyle.Density.gap
            UiLabel {text:"On";textFormat:Text.PlainText}
            UiComboBox {id:where;objectName:"CompareWhere";Layout.fillWidth:true;model:dialog.places.map(p=>AppStyle.Typography.plain(p.name));onActivated:dialog.look();Accessible.name:"The connection the other file is on"}
        }
        UiLabel {text:"File";textFormat:Text.PlainText}
        UiTextField {id:path;objectName:"ComparePath";Layout.fillWidth:true;selectByMouse:true;maximumLength:4096;placeholderText:"/folder/file";onAccepted:dialog.go();Accessible.name:"The other file's path"}
        UiLabel {Layout.fillWidth:true;text:dialog.problem.length?dialog.problem:"Or choose one from the folder its file panel shows: "+dialog.editor.asWritten(dialog.folder);textFormat:Text.PlainText;wrapMode:Text.Wrap;color:dialog.problem.length?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#aaaaaa")}
        Rectangle {
            Layout.fillWidth:true;Layout.fillHeight:true;Layout.minimumHeight:80;color:AppStyle.Theme.color("#151515");border.color:AppStyle.Theme.color("#3a3a3a")
            ListView {
                id:files;objectName:"CompareFiles";anchors.fill:parent;anchors.margins:1;clip:true;model:dialog.entries;boundsBehavior:Flickable.StopAtBounds;currentIndex:-1;activeFocusOnTab:true
                ScrollBar.vertical:ScrollBar {}
                Accessible.role:Accessible.List;Accessible.name:"Files in "+dialog.folder
                function take(){if(currentIndex>=0)path.text=dialog.join(dialog.folder,dialog.entries[currentIndex].name)}
                Keys.onUpPressed:{decrementCurrentIndex();take()}
                Keys.onDownPressed:{incrementCurrentIndex();take()}
                Keys.onReturnPressed:dialog.go()
                delegate:Rectangle {
                    id:file
                    required property var modelData
                    required property int index
                    width:ListView.view?ListView.view.width:0;height:AppStyle.Density.rowHeight;color:ListView.isCurrentItem?AppStyle.Theme.color("#42637a"):"transparent"
                    Accessible.role:Accessible.ListItem;Accessible.name:modelData.name
                    UiLabel {anchors.fill:parent;anchors.leftMargin:8;anchors.rightMargin:12;verticalAlignment:Text.AlignVCenter;elide:Text.ElideMiddle;text:dialog.editor.safe(file.modelData.name);textFormat:Text.PlainText;color:file.ListView.isCurrentItem?AppStyle.Theme.color("#ffffff"):AppStyle.Theme.color("#dedede")}
                    MouseArea {anchors.fill:parent;onClicked:{files.currentIndex=file.index;files.forceActiveFocus();files.take()}onDoubleClicked:{files.currentIndex=file.index;files.take();dialog.go()}}
                }
            }
        }
        RowLayout {
            Layout.alignment:Qt.AlignHCenter;spacing:AppStyle.Density.gap
            IconButton {objectName:"CompareGo";symbol:"accept";text:"Compare";enabled:dialog.places.length>0 && path.text.trim().length>0;onClicked:dialog.go()}
            IconButton {symbol:"cancel";text:"Cancel";onClicked:dialog.close()}
        }
    }
}
