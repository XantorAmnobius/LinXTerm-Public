import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Sets up AI apps to use LinXTerm. Nothing changes until a person has seen exactly what will.
UiDialog {
    id:dialog
    property var manager
    property var apps:[]
    property string adapter:""
    property bool adapterAvailable:false
    property bool checking:false
    property var check:null
    property string chosen:""
    property string mode:"list"
    property string outcome:""
    property bool failed:false
    // The list itself was refused: its reason goes once it can be read again.
    property bool refused:false
    property bool everyApp:false
    property string customError:""
    // How a settings file can hold its servers, for an app a person adds. The first is what most use.
    readonly property var formats:[
        {id:"json",text:"JSON, servers under \"mcpServers\" (most apps)",key:"mcpServers"},
        {id:"vscode",text:"JSON, servers under \"servers\", as in VS Code",key:"servers"},
        {id:"list",text:"JSON, the command and its arguments in one list",key:"mcp"},
        {id:"opencode",text:"JSON, as in OpenCode",key:""},
        {id:"toml",text:"TOML, as in Codex",key:""},
        {id:"yaml",text:"YAML, servers under \"mcp_servers\"",key:"mcp_servers"},
        {id:"goose",text:"YAML, as in Goose",key:""},
        {id:"paste",text:"No file: the app asks in its own window",key:""}]
    signal copyRequested(string text)
    readonly property var app:{for(let i=0;i<apps.length;i++)if(apps[i].id===chosen)return apps[i];return null}
    // Apps that are here, or all of them when asked for or looked for by name.
    readonly property var shown:{
        const words=appSearch.text.trim().toLowerCase()
        return apps.filter(a=>words?(a.name+" "+a.id).toLowerCase().includes(words):everyApp || a.here || a.state==="installed" || a.state==="different")
    }
    readonly property var customFormatKept:formats[Math.max(0,customFormat.currentIndex)]
    readonly property int hiddenCount:apps.length-shown.length
    modal:true;anchors.centerIn:parent;width:Math.min(780,parent.width-40);height:Math.min(660,parent.height-40);title:"Set up AI apps";standardButtons:Dialog.NoButton
    function options(extra){return Object.assign({input:inputOption.checked,local:localOption.checked},extra||{})}
    function call(command,args){return JSON.parse(manager.agent_action(command,JSON.stringify(args)))}
    function refresh(){const r=call("setup_list",options());if(!r.ok){outcome=r.error;failed=refused=true;adapter="";adapterAvailable=false;return}if(refused){refused=failed=false;outcome=""}if(JSON.stringify(r.value.apps)!==JSON.stringify(apps))apps=r.value.apps;customError=r.value.custom_error || "";adapter=r.value.adapter;adapterAvailable=r.value.adapter_available;checking=r.value.checking;check=r.value.check}
    function show(id,next){chosen=id;mode=next}
    function install(){
        const r=call("setup_install",options({id:chosen}))
        if(!r.ok){outcome=r.error;failed=true;mode="manual";refresh();return false}
        const done=r.value.done;outcome=(done.message||"Done.")+(done.backup?" The file as it was is saved at "+done.backup+".":"");failed=false;mode="list";refresh();return true
    }
    function remove(id){
        const r=call("setup_remove",{id:id})
        if(!r.ok){outcome=r.error;failed=true;chosen=id;mode="manual";refresh();return false}
        const done=r.value.done;outcome=(done.message||"Done.")+(done.backup?" The file as it was is saved at "+done.backup+".":"");failed=false;refresh();return true
    }
    function startAdding(){customName.text="";customFile.text="";customKey.text="";customFormat.currentIndex=0;outcome="";failed=false;mode="add";customName.forceActiveFocus()}
    // Only remembers the app. What goes into its settings is shown next, and asked for as with the others.
    function addCustom(){
        const r=call("setup_add",{app:{name:customName.text,path:customFile.text,format:customFormatKept.id,key:customFormatKept.key?customKey.text:""}})
        if(!r.ok){outcome=r.error;failed=true;return false}
        outcome=r.value.app.name+" is on the list.";failed=false;chosen=r.value.app.id;refresh()
        mode=app && app.can_install && adapterAvailable?"confirm":app && app.state==="in_app"?"manual":"list";return true
    }
    function forget(id){
        const r=call("setup_forget",{id:id})
        outcome=r.ok?"Taken off this list. Its settings file was not changed.":r.error;failed=!r.ok;refresh();return r.ok
    }
    function settle(id){appList.forceLayout();const at=shown.findIndex(a=>a.id===id);if(at>=0){appList.positionViewAtIndex(at,ListView.Contain);appList.forceLayout()}}
    function stateText(a){return ({ready:"Not set up",installed:"Set up",different:"Set up differently",unreadable:"Needs doing by hand",not_found:"Not found",in_app:"Set up inside the app",remote:"Reaches internet servers only"})[a.state]||a.state}
    function stateColour(a){return ({ready:AppStyle.Theme.color("#c8c8c8"),installed:AppStyle.Theme.color("#8fd18f"),different:AppStyle.Theme.color("#e6d7b0"),unreadable:AppStyle.Theme.color("#e4b16b"),not_found:AppStyle.Theme.color("#888888"),in_app:AppStyle.Theme.color("#c8c8c8"),remote:AppStyle.Theme.color("#888888")})[a.state]||AppStyle.Theme.color("#c8c8c8")}
    onOpened:{mode="list";everyApp=false;appSearch.text="";outcome="";failed=false;refresh()}
    Timer {interval:dialog.checking?700:3000;repeat:true;running:dialog.visible;onTriggered:dialog.refresh()}
    contentItem:ColumnLayout {spacing:AppStyle.Density.gap
        UiLabel {visible:dialog.mode==="list";text:"This adds one entry to an app's settings, so that it can start LinXTerm's adapter. You see the change first, a copy of the file is kept beside it, and nothing else in the file changes. Installed apps are only looked for when this page is open.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11)}
        UiCheckBox {id:inputOption;objectName:"SetupInput";visible:dialog.mode==="list";checked:true;text:"Let apps type into shared tabs, if Global agent access also allows it and the approval rules agree";onToggled:dialog.refresh();font.pixelSize:AppStyle.Typography.px(11)}
        UiCheckBox {id:localOption;objectName:"SetupLocal";visible:dialog.mode==="list";text:"Let apps open their own local shells on this computer";onToggled:dialog.refresh();font.pixelSize:AppStyle.Typography.px(11)}
        UiLabel {visible:dialog.mode==="list" && dialog.customError.length>0;text:dialog.customError;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b");font.pixelSize:AppStyle.Typography.px(11)}
        UiLabel {visible:dialog.mode==="list" && dialog.adapter.length>0 && !dialog.adapterAvailable;text:"LinXTerm's adapter is not at "+dialog.adapter+", so setting up here is not available. Install LinXTerm first.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b");font.pixelSize:AppStyle.Typography.px(11)}
        RowLayout {visible:dialog.mode==="list";Layout.fillWidth:true;spacing:AppStyle.Density.gap
            UiTextField {id:appSearch;objectName:"SetupSearch";Layout.fillWidth:true;maximumLength:60;placeholderText:"Find an app by name"}
            UiCheckBox {id:everyOption;objectName:"SetupEvery";checked:dialog.everyApp;text:"Also show apps not found here";onToggled:dialog.everyApp=checked;font.pixelSize:AppStyle.Typography.px(11)}
        }
        ListView {id:appList;objectName:"SetupList";visible:dialog.mode==="list";Layout.fillWidth:true;Layout.fillHeight:true;Layout.minimumHeight:120;clip:true;model:dialog.shown;spacing:2;boundsBehavior:Flickable.StopAtBounds
            ScrollBar.vertical:ScrollBar {policy:appList.contentHeight>appList.height?ScrollBar.AlwaysOn:ScrollBar.AsNeeded}
            UiLabel {anchors.centerIn:parent;visible:dialog.shown.length===0 && dialog.adapter.length>0;text:appSearch.text.trim()?"No app here has that name. Add another app below.":"No AI app was found on this computer. Show the others, or add one below.";textFormat:Text.PlainText;color:AppStyle.Theme.color("#999999")}
            delegate:Rectangle {
                required property var modelData
                width:appList.width-14;height:appRow.implicitHeight+10;color:AppStyle.Theme.color("#1b1b1b");border.color:AppStyle.Theme.color("#3a3a3a")
                RowLayout {id:appRow;anchors.left:parent.left;anchors.right:parent.right;anchors.verticalCenter:parent.verticalCenter;anchors.margins:6;spacing:6
                    ColumnLayout {Layout.fillWidth:true;spacing:1
                        RowLayout {
                            UiLabel {text:modelData.name;font.bold:true;textFormat:Text.PlainText}
                            UiLabel {text:dialog.stateText(modelData);color:dialog.stateColour(modelData);textFormat:Text.PlainText;font.pixelSize:AppStyle.Typography.px(11)}
                            Item {Layout.fillWidth:true}
                        }
                        UiLabel {visible:modelData.path.length>0;text:modelData.path;textFormat:Text.PlainText;elide:Text.ElideMiddle;Layout.fillWidth:true;color:AppStyle.Theme.color("#999999");font.pixelSize:AppStyle.Typography.px(10)}
                        UiLabel {visible:modelData.note.length>0;text:modelData.note;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#999999");font.pixelSize:AppStyle.Typography.px(10)}
                        UiLabel {visible:modelData.state==="unreadable";text:modelData.message;textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:AppStyle.Theme.color("#e4b16b");font.pixelSize:AppStyle.Typography.px(10)}
                    }
                    IconButton {objectName:"SetupInstall-"+modelData.id;visible:modelData.can_install;enabled:dialog.adapterAvailable;symbol:"download";text:modelData.state==="different"?"Update…":"Set up…";onClicked:dialog.show(modelData.id,"confirm")}
                    IconButton {objectName:"SetupRemove-"+modelData.id;visible:modelData.can_remove;symbol:"delete";text:"Remove";onClicked:dialog.remove(modelData.id)}
                    IconButton {objectName:"SetupManual-"+modelData.id;symbol:"copy";text:modelData.state==="in_app"?"Steps…":modelData.state==="remote"?"Why":"By hand";onClicked:dialog.show(modelData.id,"manual")}
                    IconButton {objectName:"SetupForget-"+modelData.id;visible:modelData.custom;symbol:"close";text:"Take off the list";onClicked:dialog.forget(modelData.id)}
                }
            }
        }
        ColumnLayout {objectName:"SetupConfirm";visible:dialog.mode==="confirm" && dialog.app!==null;Layout.fillWidth:true;Layout.fillHeight:true;spacing:AppStyle.Density.gap
            UiLabel {text:"Set up "+(dialog.app?dialog.app.name:"");font.bold:true;textFormat:Text.PlainText}
            UiLabel {text:"File: "+(dialog.app?dialog.app.path:"");textFormat:Text.PlainText;wrapMode:Text.WrapAnywhere;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11)}
            UiLabel {visible:!!dialog.app && !!dialog.app.current;text:"Now it starts: "+(dialog.app?dialog.app.current||"":"");textFormat:Text.PlainText;wrapMode:Text.WrapAnywhere;Layout.fillWidth:true;color:AppStyle.Theme.color("#e6d7b0");font.pixelSize:AppStyle.Typography.px(11)}
            UiLabel {text:"This entry goes into the file. Everything else stays as it is.";textFormat:Text.PlainText;Layout.fillWidth:true}
            Rectangle {Layout.fillWidth:true;Layout.fillHeight:true;color:AppStyle.Theme.color("#101010");border.color:AppStyle.Theme.color("#555555");clip:true
                ScrollView {anchors.fill:parent;anchors.margins:5;contentWidth:availableWidth
                    TextEdit {objectName:"SetupSnippet";width:parent.width;readOnly:true;selectByMouse:true;textFormat:TextEdit.PlainText;wrapMode:TextEdit.WrapAnywhere;color:AppStyle.Theme.color("#ffffff");font.family:"monospace";font.pixelSize:AppStyle.Typography.px(12);text:dialog.app?dialog.app.snippet:""}
                }
            }
            RowLayout {Layout.fillWidth:true
                Item {Layout.fillWidth:true}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:dialog.mode="list"}
                IconButton {objectName:"SetupConfirmButton";symbol:"accept";text:"Make this change";onClicked:dialog.install()}
            }
        }
        ColumnLayout {objectName:"SetupManual";visible:dialog.mode==="manual" && dialog.app!==null;Layout.fillWidth:true;Layout.fillHeight:true;spacing:AppStyle.Density.gap
            UiLabel {text:!dialog.app?"":dialog.app.state==="remote"?dialog.app.name:dialog.app.state==="in_app"?"Set up "+dialog.app.name:"Set up "+dialog.app.name+" by hand";font.bold:true;textFormat:Text.PlainText}
            Rectangle {Layout.fillWidth:true;Layout.fillHeight:true;color:AppStyle.Theme.color("#101010");border.color:AppStyle.Theme.color("#555555");clip:true
                ScrollView {anchors.fill:parent;anchors.margins:5;contentWidth:availableWidth
                    TextEdit {objectName:"SetupSteps";width:parent.width;readOnly:true;selectByMouse:true;textFormat:TextEdit.PlainText;wrapMode:TextEdit.Wrap;color:AppStyle.Theme.color("#ffffff");font.family:"monospace";font.pixelSize:AppStyle.Typography.px(12);text:dialog.app?dialog.app.manual:""}
                }
            }
            RowLayout {Layout.fillWidth:true
                IconButton {visible:!!dialog.app && dialog.app.state!=="remote";symbol:"copy";text:"Copy the steps";onClicked:dialog.copyRequested(dialog.app?dialog.app.manual:"")}
                IconButton {objectName:"SetupCopyCommand";visible:!!dialog.app && dialog.app.state==="in_app";symbol:"copy";text:"Copy the command";onClicked:dialog.copyRequested(dialog.adapter)}
                IconButton {visible:!!dialog.app && dialog.app.snippet.length>0;symbol:"copy";text:"Copy the entry";onClicked:dialog.copyRequested(dialog.app?dialog.app.snippet:"")}
                Item {Layout.fillWidth:true}
                IconButton {symbol:"close";text:"Back";onClicked:dialog.mode="list"}
            }
        }
        ColumnLayout {objectName:"SetupAdd";visible:dialog.mode==="add";Layout.fillWidth:true;Layout.fillHeight:true;spacing:AppStyle.Density.gap
            UiLabel {text:"Add another AI app";font.bold:true;textFormat:Text.PlainText}
            UiLabel {text:"For an app that is not on the list and can start MCP servers on this computer. Its documentation says which file it keeps them in, and shows an example to compare with below. You see the change before it is made.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11)}
            GridLayout {columns:2;Layout.fillWidth:true;columnSpacing:AppStyle.Density.gap;rowSpacing:AppStyle.Density.gap
                UiLabel {text:"Name"}
                UiTextField {id:customName;objectName:"SetupCustomName";Layout.fillWidth:true;maximumLength:60;placeholderText:"What the app is called"}
                UiLabel {text:"It keeps servers in"}
                UiComboBox {id:customFormat;objectName:"SetupCustomFormat";Layout.fillWidth:true;model:dialog.formats.map(f=>f.text)}
                UiLabel {visible:dialog.customFormatKept.id!=="paste";text:"Settings file"}
                RowLayout {visible:dialog.customFormatKept.id!=="paste";Layout.fillWidth:true
                    UiTextField {id:customFile;objectName:"SetupCustomFile";Layout.fillWidth:true;maximumLength:1000;placeholderText:Qt.platform.os==="windows"?"Such as %APPDATA%\\App\\mcp.json or ~\\.app\\mcp.json":"Such as ~/.config/app/mcp.json"}
                    IconButton {symbol:"folder";text:"Browse…";onClicked:customPicker.open()}
                }
                UiLabel {visible:dialog.customFormatKept.key.length>0;text:"Key that holds them"}
                UiTextField {id:customKey;objectName:"SetupCustomKey";visible:dialog.customFormatKept.key.length>0;Layout.fillWidth:true;maximumLength:120;placeholderText:dialog.customFormatKept.key+(dialog.customFormatKept.id==="yaml"?"":", or another; a dot goes one level down")}
            }
            Item {Layout.fillHeight:true}
            RowLayout {Layout.fillWidth:true
                Item {Layout.fillWidth:true}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:{dialog.outcome="";dialog.mode="list"}}
                IconButton {objectName:"SetupAddButton";symbol:"accept";text:"Next";onClicked:dialog.addCustom()}
            }
        }
        UiLabel {objectName:"SetupOutcome";visible:text.length>0;text:dialog.outcome;textFormat:Text.PlainText;wrapMode:Text.WrapAnywhere;Layout.fillWidth:true;color:dialog.failed?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#8fd18f");font.pixelSize:AppStyle.Typography.px(11)}
        UiLabel {objectName:"SetupCheck";visible:dialog.mode==="list" && (dialog.checking || dialog.check!==null);text:dialog.checking?"Checking that the adapter starts…":dialog.check && dialog.check.ok?"The adapter starts and offers "+dialog.check.tools+" tools. The app has not been tried: start it again and look for LinXTerm in it.":dialog.check?dialog.check.error:"";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;color:dialog.check && !dialog.check.ok?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#c8c8c8");font.pixelSize:AppStyle.Typography.px(11)}
        RowLayout {visible:dialog.mode==="list";Layout.fillWidth:true
            IconButton {objectName:"SetupAddOther";symbol:"add";text:"Add another app…";onClicked:dialog.startAdding()}
            UiLabel {visible:dialog.hiddenCount>0 && !appSearch.text.trim();text:dialog.hiddenCount+" more it knows";textFormat:Text.PlainText;color:AppStyle.Theme.color("#999999");font.pixelSize:AppStyle.Typography.px(11)}
            Item {Layout.fillWidth:true}
            IconButton {symbol:"cancel";text:"Close";onClicked:dialog.close()}
        }
    }
    UiFileDialog {id:customPicker;title:"The app's settings file";nameFilters:["Settings (*.json *.jsonc *.toml *.yaml *.yml)","All files (*)"];onAccepted:customFile.text=dialog.manager.local_file_path(selectedFile)}
}
