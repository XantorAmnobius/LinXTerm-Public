import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Workspaces: Work, Home, DEV, TEST, each with its own sessions, tabs, layout,
// settings and sign-in, each opened in a LinXTerm of its own. Made, named, coloured, opened and
// put aside here; the default one stays.
UiDialog {
    id:dialog
    objectName:"WorkspacesDialog"
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    required property var act
    signal changed()
    signal openRequested(string id)
    parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
    width:Math.min(620,parent?parent.width-40:620);height:Math.min(580,parent?parent.height-40:580)
    title:"Workspaces";standardButtons:Dialog.NoButton
    property var list:[]
    property string chosen:""
    property string message:""
    property bool failed:false
    readonly property var chosenOne:list.find(w=>w.id===chosen) || null
    readonly property var colours:["#4f8fd6","#3fa66b","#d08a2c","#a865c9","#d05a5a","#2aa7a7","#8f9b3a","#c25d97"]
    property var shortcuts:({})
    function setShortcuts(changed){const s=Object.assign({},shortcuts,changed);return report(act("workspaces_shortcuts",s),"Shortcut saved.")}
    function setHotkey(sequence){if(chosenOne)return report(act("workspaces_hotkey",{id:chosen,hotkey:sequence}),sequence?"“"+chosenOne.name+"” comes to the front with "+sequence+".":"Shortcut taken away.")}
    function refresh(){const r=act("workspaces_list",{});if(r.ok){shortcuts=r.value.shortcuts || {};list=r.value.workspaces;if(!list.some(w=>w.id===chosen))chosen=(list.find(w=>w.current) || list[0] || {}).id || ""}else{failed=true;message=r.error}}
    function report(r,done){failed=!r.ok;message=r.ok?done:r.error;refresh();changed();return r}
    function show(creating){message="";refresh();open();if(creating){newName.clear();newName.forceActiveFocus()}}
    function create(){
        const r=report(act("workspaces_create",{name:newName.text}),"Made the workspace “"+newName.text.trim()+"”. Open it to add its sessions.")
        if(r.ok){chosen=r.value.workspace.id;newName.clear()}
        return r
    }
    function rename(){if(chosenOne)return report(act("workspaces_rename",{id:chosen,name:nameField.text,colour:chosenOne.colour}),"Renamed.")}
    function recolour(colour){if(chosenOne)return report(act("workspaces_rename",{id:chosen,name:chosenOne.name,colour:colour}),"")}
    function remove(){const one=chosenOne;if(!one)return;const r=report(act("workspaces_remove",{id:one.id}),"“"+one.name+"” was taken out of the list. Its folder is kept, renamed, so nothing in it is lost.");confirmRemove.close();return r}
    contentItem:ColumnLayout {
        spacing:8
        PlainLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#aab4bd");font.pixelSize:AppStyle.Typography.px(11)
            text:"Each workspace keeps its own saved sessions, folders, open tabs, layout, settings and sign-in, and opens in a LinXTerm window of its own, so one can be locked or closed while another goes on. Sessions can be copied or moved from one to another."}
        RowLayout {
            Layout.fillWidth:true;Layout.fillHeight:true;spacing:8
            Rectangle {
                Layout.fillHeight:true;Layout.preferredWidth:250;color:AppStyle.Theme.color("#1b1b1b");border.color:AppStyle.Theme.color("#3a3a3a");radius:2
                ListView {
                    id:listView;objectName:"WorkspacesList";anchors.fill:parent;anchors.margins:2;clip:true;model:dialog.list
                    delegate:ItemDelegate {
                        id:row;required property var modelData;width:listView.width;Accessible.name:AppStyle.Typography.textsIn(contentItem);height:AppStyle.Density.rowHeight+4;padding:0;leftPadding:8
                        background:Rectangle {color:dialog.chosen===row.modelData.id?AppStyle.Theme.color("#354756"):row.hovered?AppStyle.Theme.color("#252a2e"):"transparent"}
                        contentItem:RowLayout {spacing:8
                            Rectangle {width:12;height:12;radius:3;color:row.modelData.colour;border.color:AppStyle.Theme.color("#d0d0d0")}
                            PlainLabel {text:row.modelData.name;Layout.fillWidth:true;elide:Text.ElideRight;font.bold:row.modelData.current}
                            PlainLabel {text:row.modelData.current?"this one":row.modelData.open?"open":"";color:AppStyle.Theme.color("#8f9aa3");font.pixelSize:AppStyle.Typography.px(10);Layout.rightMargin:6}
                        }
                        onClicked:dialog.chosen=modelData.id
                        onDoubleClicked:if(!modelData.current)dialog.openRequested(modelData.id)
                    }
                }
            }
            ColumnLayout {
                Layout.fillWidth:true;Layout.fillHeight:true;spacing:6
                PlainLabel {text:"New workspace";font.bold:true}
                RowLayout {Layout.fillWidth:true
                    UiTextField {id:newName;objectName:"WorkspaceNewName";Layout.fillWidth:true;placeholderText:"Name, such as Work, Home, DEV or TEST";maximumLength:40;onAccepted:dialog.create()}
                    IconButton {objectName:"WorkspaceCreate";symbol:"add";text:"Make";enabled:newName.text.trim().length>0;onClicked:dialog.create()}
                }
                PlainLabel {text:dialog.chosenOne?"“"+dialog.chosenOne.name+"”":"";font.bold:true;Layout.topMargin:8;visible:!!dialog.chosenOne}
                RowLayout {visible:!!dialog.chosenOne;Layout.fillWidth:true
                    UiTextField {id:nameField;objectName:"WorkspaceName";Layout.fillWidth:true;text:dialog.chosenOne?dialog.chosenOne.name:"";maximumLength:40;onAccepted:dialog.rename()}
                    IconButton {objectName:"WorkspaceRename";symbol:"rename";text:"Rename";enabled:!!dialog.chosenOne && nameField.text.trim()!==dialog.chosenOne.name;onClicked:dialog.rename()}
                }
                Flow {visible:!!dialog.chosenOne;Layout.fillWidth:true;spacing:6
                    Repeater {model:dialog.colours
                        Rectangle {required property string modelData;width:22;height:22;radius:4;color:modelData;border.width:dialog.chosenOne && dialog.chosenOne.colour===modelData?2:1;border.color:dialog.chosenOne && dialog.chosenOne.colour===modelData?"white":AppStyle.Theme.color("#555555")
                            MouseArea {anchors.fill:parent;onClicked:dialog.recolour(parent.modelData)}}}
                }
                RowLayout {visible:!!dialog.chosenOne;Layout.fillWidth:true
                    PlainLabel {text:"Shortcut"}
                    ShortcutField {objectName:"WorkspaceHotkey";Layout.fillWidth:true;sequence:dialog.chosenOne?dialog.chosenOne.hotkey || "":"";onChosen:function(sequence){dialog.setHotkey(sequence)}}
                }
                RowLayout {visible:!!dialog.chosenOne
                    IconButton {objectName:"WorkspaceOpen";symbol:"connect";text:dialog.chosenOne && dialog.chosenOne.open?"Bring to front":"Open";enabled:!!dialog.chosenOne && !dialog.chosenOne.current;onClicked:dialog.openRequested(dialog.chosen)}
                    IconButton {objectName:"WorkspaceRemove";symbol:"delete";text:"Remove…";enabled:!!dialog.chosenOne && dialog.chosenOne.id!=="default" && !dialog.chosenOne.current && !dialog.chosenOne.open;onClicked:confirmRemove.open()}
                }
                Item {Layout.fillHeight:true}
                PlainLabel {text:"Switching between open workspaces";font.bold:true}
                GridLayout {columns:2;Layout.fillWidth:true;columnSpacing:6;rowSpacing:4
                    PlainLabel {text:"Next"} ShortcutField {objectName:"WorkspaceNext";Layout.fillWidth:true;sequence:dialog.shortcuts.next_workspace || "";onChosen:function(sequence){dialog.setShortcuts({next_workspace:sequence})}}
                    PlainLabel {text:"Previous"} ShortcutField {objectName:"WorkspacePrevious";Layout.fillWidth:true;sequence:dialog.shortcuts.previous_workspace || "";onChosen:function(sequence){dialog.setShortcuts({previous_workspace:sequence})}}
                }
                PlainLabel {objectName:"WorkspaceMessage";visible:dialog.message.length>0;text:dialog.message;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:dialog.failed?AppStyle.Theme.color("#f08a7a"):AppStyle.Theme.color("#8ed49c")}
            }
        }
        RowLayout {Layout.fillWidth:true
            Item {Layout.fillWidth:true}
            IconButton {symbol:"cancel";text:"Close";onClicked:dialog.close()}
        }
    }
    UiDialog {
        id:confirmRemove;parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:420;title:"Take the workspace out?";standardButtons:Dialog.NoButton
        contentItem:ColumnLayout {spacing:8
            PlainLabel {text:"“"+(dialog.chosenOne?dialog.chosenOne.name:"")+"” leaves the list. Its folder, with its sessions and settings, is kept under another name in the workspaces folder, so nothing is deleted.";wrapMode:Text.WordWrap;Layout.fillWidth:true}
            RowLayout {Layout.alignment:Qt.AlignRight
                IconButton {symbol:"cancel";text:"Keep it";onClicked:confirmRemove.close()}
                IconButton {objectName:"WorkspaceRemoveYes";symbol:"delete";text:"Take it out";onClicked:dialog.remove()}}
        }
    }
}
