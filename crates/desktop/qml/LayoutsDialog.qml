import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Layouts saved by name: what is open, in which windows and panes, to open again when asked.
UiDialog {
    id:dialog
    property var workspace
    property var layouts:[]
    property string message:""
    property bool failed:false
    property string renaming:""
    modal:true;title:"Layouts";standardButtons:Dialog.NoButton
    function refresh(){layouts=workspace.namedLayouts()}
    function report(r,done){failed=!r.ok;message=r.ok?done:r.error;refresh();return r.ok}
    function saveCurrent(name){return report(workspace.saveNamedLayout(name),"Saved as "+name.trim()+".")}
    function openLayout(name){const r=workspace.openNamedLayout(name);if(r.ok)dialog.close();else report(r,"");return r.ok}
    function rename(name,newName){renaming="";return report(workspace.renameNamedLayout(name,newName),"Renamed.")}
    function remove(name){return report(workspace.deleteNamedLayout(name),"Deleted "+name+".")}
    onOpened:{message="";failed=false;renaming="";refresh()}
    contentItem:ColumnLayout {spacing:AppStyle.Density.gap
        UiLabel {text:"Save what is open now, its windows, panes and tabs, under a name. Opening a layout opens its tabs beside any already open, and connects them then, not before.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11)}
        RowLayout {Layout.fillWidth:true
            UiTextField {id:nameField;objectName:"LayoutName";Layout.fillWidth:true;placeholderText:"Name for what is open now";maximumLength:80;onAccepted:if(dialog.saveCurrent(text))text=""}
            IconButton {objectName:"LayoutSave";symbol:"save";text:"Save current";enabled:nameField.text.trim().length>0;onClicked:if(dialog.saveCurrent(nameField.text))nameField.text=""}
        }
        UiLabel {visible:dialog.layouts.length===0;text:"No layouts saved yet.";textFormat:Text.PlainText;color:AppStyle.Theme.color("#a8a8a8")}
        ListView {id:list;objectName:"LayoutList";Layout.fillWidth:true;Layout.fillHeight:true;Layout.minimumHeight:120;clip:true;model:dialog.layouts;spacing:2;boundsBehavior:Flickable.StopAtBounds
            ScrollBar.vertical:ScrollBar {}
            delegate:Rectangle {
                id:row
                required property var modelData
                width:list.width-14;height:line.implicitHeight+10;color:AppStyle.Theme.color("#1b1b1b");border.color:AppStyle.Theme.color("#3a3a3a")
                RowLayout {id:line;anchors.left:parent.left;anchors.right:parent.right;anchors.verticalCenter:parent.verticalCenter;anchors.margins:6;spacing:6
                    ColumnLayout {Layout.fillWidth:true;spacing:0;visible:dialog.renaming!==row.modelData.name
                        UiLabel {text:row.modelData.name;font.bold:true;textFormat:Text.PlainText;elide:Text.ElideRight;Layout.fillWidth:true}
                        UiLabel {text:row.modelData.tabs+(row.modelData.tabs===1?" tab":" tabs")+(row.modelData.windows>1?" in "+row.modelData.windows+" windows":"");textFormat:Text.PlainText;color:AppStyle.Theme.color("#a8a8a8");font.pixelSize:AppStyle.Typography.px(11)}
                    }
                    UiTextField {id:newName;visible:dialog.renaming===row.modelData.name;Layout.fillWidth:true;text:row.modelData.name;maximumLength:80;onAccepted:dialog.rename(row.modelData.name,text)}
                    IconButton {visible:dialog.renaming===row.modelData.name;symbol:"accept";text:"Rename";onClicked:dialog.rename(row.modelData.name,newName.text)}
                    IconButton {visible:dialog.renaming===row.modelData.name;symbol:"cancel";text:"Cancel";onClicked:dialog.renaming=""}
                    IconButton {visible:dialog.renaming!==row.modelData.name;objectName:"LayoutOpen-"+row.modelData.name;symbol:"connect";text:"Open";onClicked:dialog.openLayout(row.modelData.name)}
                    IconButton {visible:dialog.renaming!==row.modelData.name;symbol:"edit";text:"Rename…";onClicked:dialog.renaming=row.modelData.name}
                    IconButton {visible:dialog.renaming!==row.modelData.name;symbol:"delete";text:"Delete";onClicked:dialog.remove(row.modelData.name)}
                }
            }
        }
        UiLabel {visible:dialog.message.length>0;text:dialog.message;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:dialog.failed?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#8fd18f");font.pixelSize:AppStyle.Typography.px(11)}
        RowLayout {Layout.fillWidth:true
            Item {Layout.fillWidth:true}
            IconButton {symbol:"cancel";text:"Close";onClicked:dialog.close()}
        }
    }
}
