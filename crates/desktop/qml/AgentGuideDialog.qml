import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// The agent guide: what agents connecting through LinXTerm are told, kept in
// agent-guide.json beside the saved sessions. LinXTerm's own part can be rewritten and restored;
// the general guide, practices, rules for folders, sessions or kinds of connection, and documents
// are the person's own. The preview shows exactly what an agent receives. Agents only read it.
UiDialog {
    id:dialog
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    // A framed text box, so that an empty one still shows where to write.
    component GuideText: TextArea {
        textFormat:TextEdit.PlainText;selectByMouse:true
        background:Rectangle {color:parent.palette.base;radius:2;border.width:1;border.color:parent.activeFocus?parent.palette.highlight:parent.palette.mid}
    }
    objectName:"AgentGuideDialog"
    parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
    width:Math.min(940,parent ? parent.width-40 : 940)
    height:Math.min(660,parent ? parent.height-40 : 660)
    title:"Agent guide"
    standardButtons:Dialog.NoButton
    required property var manager
    property var view:({})
    property var guide:({practices:[],rules:[],documents:[]})
    property int basedOn:1
    property bool dirty:false
    property string problem:""
    property string notice:""
    // The list being edited on the Practices, Rules or Documents page, and its chosen row.
    readonly property string list:["","","practices","rules","documents",""][pages.currentIndex] || ""
    property int chosen:-1
    readonly property var items:list ? (guide[list] || []) : []
    readonly property var item:chosen>=0 && chosen<items.length ? items[chosen] : null
    property bool loading:false
    property string previewText:""

    function act(name,payload){const r=JSON.parse(manager.action(name,JSON.stringify(payload || {})));problem=r.ok?"":r.error;return r}
    function take(v){
        loading=true
        view=v;guide=JSON.parse(JSON.stringify(v.guide));basedOn=v.based_on
        builtinText.text=guide.builtin_text;generalText.text=guide.general || ""
        chosen=-1;loading=false;dirty=false;loadItem()
    }
    function show(){const r=act("agent_guide_get");if(r.ok){take(r.value);notice="";pages.currentIndex=0;open()}return r}
    function working(){const g=JSON.parse(JSON.stringify(guide));g.builtin_text=builtinText.text;g.general=generalText.text;return g}
    function payload(extra){return Object.assign({guide:working(),based_on:basedOn},extra || {})}
    function saveGuide(){
        const r=act("agent_guide_save",payload())
        if(r.ok){take(r.value);notice="Saved. Agents get version "+r.value.version+" with their next answer."}
        return r
    }
    function changed(){if(!loading)dirty=true}
    // Edits go straight into the working copy.
    function setField(key,value){
        if(loading || !item)return
        const g=JSON.parse(JSON.stringify(guide));g[list][chosen][key]=value;guide=g;changed()
    }
    function newId(stem){
        const all=[].concat(guide.practices || [],guide.rules || [],guide.documents || []).map(x=>x.id)
        let n=1;while(all.includes(stem+"-"+n))n++
        return stem+"-"+n
    }
    function addItem(){
        const g=JSON.parse(JSON.stringify(guide))
        const fresh=list==="practices"?{id:newId("practice"),title:"New practice",text:"",enabled:true}
            :list==="rules"?{id:newId("rule"),title:"New rule",text:"",enabled:true}
            :{id:newId("document"),title:"New document",text:"Write the document here."}
        g[list]=(g[list] || []).concat([fresh]);guide=g;chosen=g[list].length-1;changed();loadItem();itemTitle.forceActiveFocus();itemTitle.selectAll()
    }
    function removeItem(){if(!item)return;const g=JSON.parse(JSON.stringify(guide));g[list].splice(chosen,1);guide=g;chosen=Math.min(chosen,g[list].length-1);changed();loadItem()}
    function moveItem(step){
        const to=chosen+step;if(!item || to<0 || to>=items.length)return
        const g=JSON.parse(JSON.stringify(guide)),a=g[list];const t=a[chosen];a[chosen]=a[to];a[to]=t;guide=g;chosen=to;changed()
    }
    function choose(index){chosen=index;loadItem()}
    function loadItem(){
        loading=true
        const it=item || {}
        itemTitle.text=it.title || "";itemText.text=list==="documents"?(it.text || ""):(it.text || "");itemOn.checked=it.enabled!==false
        ruleCheck.text=it.check || "";ruleFolders.text=(it.folders || []).join("\n")
        docFile.checked=!!it.path;docPath.text=it.path || ""
        loading=false
    }
    function toggleKind(kind,on){if(!item)return;const k=(item.kinds || []).filter(x=>x!==kind);if(on)k.push(kind);setField("kinds",(view.kinds || []).filter(x=>k.includes(x)))}
    function addSession(id){if(!item || !id)return;const s=(item.sessions || []).filter(x=>x!==id);s.push(id);setField("sessions",s)}
    function sessionName(id){const s=(view.sessions || []).find(x=>x.id===id);return s?s.name+(s.folder?" ("+s.folder+")":""):id+" (no longer saved)"}
    function setDocumentKind(file){
        if(!item)return
        const g=JSON.parse(JSON.stringify(guide)),d=g.documents[chosen]
        if(file){d.path=docPath.text;delete d.text}else{d.text=itemText.text || "Write the document here.";delete d.path}
        guide=g;changed();loadItem()
    }
    function addTemplate(name){
        const r=act("agent_guide_template",payload({name:name}))
        if(r.ok){const keep=dirty;take(r.value);dirty=keep || r.value.added>0;notice=r.value.added?r.value.added+" items added from "+name+"; save to keep them.":"Everything in "+name+" is here already."}
        return r
    }
    // "Force agent to look at the guide".
    function setReading(on){if(loading)return;const g=JSON.parse(JSON.stringify(guide));g.require_reading=on;guide=g;changed()}
    function restoreBuiltin(){builtinText.text=view.builtin_default;basedOn=view.builtin_version;changed()}
    function keepMine(){basedOn=view.builtin_version;view=Object.assign({},view,{builtin_update:false});changed()}
    function refreshPreview(){
        const s=previewSession.currentIndex>0?(view.sessions || [])[previewSession.currentIndex-1]:null
        const r=act("agent_guide_preview",payload({session:s?s.id:""}))
        previewText=r.ok?(previewShort.checked?r.value.summary:r.value.full):""
        return r
    }
    function page(index){pages.currentIndex=index}
    function importFrom(path){const r=act("agent_guide_import",{path:path});if(r.ok){take(r.value);dirty=true;notice="Imported; save to use it."}return r}
    function exportTo(path){const r=act("agent_guide_export",payload({path:path}));if(r.ok)notice="Exported to "+r.value.path+".";return r}

    contentItem:ColumnLayout {
        spacing:8
        TabBar {
            id:pages;Layout.fillWidth:true
            onCurrentIndexChanged:{dialog.chosen=-1;dialog.loadItem();if(currentIndex===5)dialog.refreshPreview()}
            TabButton {text:"Using LinXTerm"}
            TabButton {text:"General guide"}
            TabButton {objectName:"GuidePracticesTab";text:"Practices"}
            TabButton {text:"Rules"}
            TabButton {text:"Documents"}
            TabButton {text:"Preview"}
        }
        StackLayout {
            Layout.fillWidth:true;Layout.fillHeight:true;currentIndex:[0,1,2,2,2,3][pages.currentIndex]
            // LinXTerm's own part: kept current by LinXTerm unless rewritten here.
            ColumnLayout {
                spacing:6
                UiCheckBox {id:forceReading;objectName:"GuideForceReading";wrap:true;Layout.fillWidth:true;text:"Force agent to look at the guide"
                    checked:dialog.guide.require_reading===true
                    onToggled:{dialog.setReading(checked);checked=Qt.binding(()=>dialog.guide.require_reading===true)}}
                PlainLabel {Layout.fillWidth:true;Layout.leftMargin:28;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#9aa2a6");font.pixelSize:AppStyle.Typography.px(11)
                    text:"An agent's tools are refused until it has read this whole guide and handed back the access code at its end; again whenever you change the guide. It shows the agent read the guide, not that it follows it: agent access, approvals and the risk meter still hold."}
                PlainLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;text:"How agents use LinXTerm safely. LinXTerm keeps this text current with its tools; once you change it, yours is kept, and a newer LinXTerm shows its own beside it to choose from."}
                Rectangle {
                    visible:!!dialog.view.builtin_update;Layout.fillWidth:true;implicitHeight:updateRow.implicitHeight+12;color:AppStyle.Theme.color("#3a3420");radius:3
                    RowLayout {id:updateRow;anchors.fill:parent;anchors.margins:6
                        PlainLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;text:"LinXTerm's own text has changed since you rewrote yours. Its new text is below yours."}
                        IconButton {symbol:"accept";text:"Use LinXTerm's";onClicked:dialog.restoreBuiltin()}
                        IconButton {symbol:"cancel";text:"Keep mine";onClicked:dialog.keepMine()}
                    }
                }
                ScrollView {Layout.fillWidth:true;Layout.fillHeight:true
                    GuideText {id:builtinText;objectName:"GuideBuiltin";wrapMode:TextEdit.Wrap;onTextChanged:dialog.changed()}}
                GuideText {visible:!!dialog.view.builtin_update;Layout.fillWidth:true;Layout.preferredHeight:150;clip:true;readOnly:true;wrapMode:TextEdit.Wrap;text:dialog.view.builtin_default || ""}
                RowLayout {
                    PlainLabel {Layout.fillWidth:true;text:builtinText.text.trim()===(dialog.view.builtin_default || "").trim()?"LinXTerm's own text.":"Your own text."}
                    IconButton {objectName:"GuideRestore";symbol:"reconnect";text:"Restore LinXTerm's guide";onClicked:dialog.restoreBuiltin()}
                }
            }
            ColumnLayout {
                spacing:6
                PlainLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;text:"Your own words for every agent, such as \"Always make a backup or a way back before changing a system.\" Keep passwords and keys out: agents read this, and it may be shared."}
                ScrollView {Layout.fillWidth:true;Layout.fillHeight:true
                    GuideText {id:generalText;objectName:"GuideGeneral";wrapMode:TextEdit.Wrap;placeholderText:"Always make a backup or a way back before changing a system.";onTextChanged:dialog.changed()}}
            }
            // Practices, rules and documents share one page: the list, and the chosen one's editor.
            RowLayout {
                spacing:10
                ColumnLayout {
                    Layout.preferredWidth:280;Layout.maximumWidth:280;Layout.fillHeight:true
                    PlainLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;text:dialog.list==="practices"?"Short items every agent should follow, each on or off."
                        :dialog.list==="rules"?"Items for some places only: folders of saved sessions (with the folders inside), single sessions, or kinds of connection. One limited to nothing applies everywhere."
                        :"Runbooks or notes agents may read, as text or a file you choose."}
                    ListView {
                        id:itemList;objectName:"GuideItemList"
                        Layout.fillWidth:true;Layout.fillHeight:true;clip:true;model:dialog.items
                        ScrollBar.vertical:ScrollBar {}
                        delegate:ItemDelegate {
                            required property var modelData
                            required property int index
                            width:itemList.width-12;height:AppStyle.Density.rowHeight+4
                            highlighted:index===dialog.chosen
                            text:AppStyle.Typography.plain((modelData.enabled===false?"(off) ":"")+modelData.title)
                            onClicked:dialog.choose(index)
                        }
                    }
                    RowLayout {
                        IconButton {objectName:"GuideAdd";symbol:"add";text:"Add";onClicked:dialog.addItem()}
                        IconButton {symbol:"delete";text:"Remove";enabled:!!dialog.item;onClicked:dialog.removeItem()}
                        IconButton {symbol:"insert-above";text:"Up";enabled:dialog.chosen>0;onClicked:dialog.moveItem(-1)}
                        IconButton {symbol:"insert-below";text:"Down";enabled:!!dialog.item && dialog.chosen<dialog.items.length-1;onClicked:dialog.moveItem(1)}
                    }
                }
                ColumnLayout {
                    id:editor
                    enabled:!!dialog.item
                    Layout.fillWidth:true;Layout.fillHeight:true
                    spacing:6
                    RowLayout {
                        PlainLabel {text:"Name"}
                        UiTextField {id:itemTitle;objectName:"GuideItemTitle";Layout.fillWidth:true;maximumLength:80;onTextEdited:dialog.setField("title",text)}
                        UiCheckBox {id:itemOn;objectName:"GuideItemOn";visible:dialog.list!=="documents";text:"On";onToggled:dialog.setField("enabled",checked)}
                    }
                    RowLayout {visible:dialog.list==="documents"
                        UiRadioButton {id:docText;text:"Text";checked:!docFile.checked;onToggled:if(checked)dialog.setDocumentKind(false)}
                        UiRadioButton {id:docFile;text:"A file";onToggled:if(checked)dialog.setDocumentKind(true)}
                        UiTextField {id:docPath;objectName:"GuideDocumentPath";visible:docFile.checked;Layout.fillWidth:true;placeholderText:"The file's full path";onTextEdited:dialog.setField("path",text)}
                        IconButton {visible:docFile.checked;symbol:"folder";text:"Choose…";onClicked:documentFile.open()}
                    }
                    ScrollView {visible:!(dialog.list==="documents" && docFile.checked);Layout.fillWidth:true;Layout.fillHeight:true
                        GuideText {id:itemText;objectName:"GuideItemText";wrapMode:TextEdit.Wrap;placeholderText:dialog.list==="rules"?"Production: never restart a service without asking.":"";onTextChanged:dialog.setField("text",text)}}
                    ColumnLayout {visible:dialog.list==="rules";Layout.fillWidth:true;spacing:4
                        PlainLabel {text:"Applies to these kinds of connection"}
                        Flow {Layout.fillWidth:true;spacing:8
                            Repeater {model:dialog.view.kinds || []
                                delegate:UiCheckBox {required property string modelData;text:modelData;checked:!!dialog.item && (dialog.item.kinds || []).includes(modelData)
                                    onToggled:{dialog.toggleKind(modelData,checked);checked=Qt.binding(()=>!!dialog.item && (dialog.item.kinds || []).includes(modelData))}}}}
                        RowLayout {
                            PlainLabel {text:"Folders, one a line"}
                            UiComboBox {id:folderChoice;Layout.fillWidth:true;model:dialog.view.folders || []}
                            IconButton {symbol:"add";text:"Add";enabled:folderChoice.count>0;onClicked:{ruleFolders.text=(ruleFolders.text.trim()?ruleFolders.text.trim()+"\n":"")+folderChoice.currentText}}
                        }
                        GuideText {id:ruleFolders;objectName:"GuideRuleFolders";Layout.fillWidth:true;Layout.preferredHeight:52;wrapMode:TextEdit.NoWrap;textFormat:TextEdit.PlainText;onTextChanged:dialog.setField("folders",text.split("\n").map(x=>x.trim()).filter(x=>x.length))}
                        RowLayout {
                            PlainLabel {text:"Sessions"}
                            UiComboBox {id:sessionChoice;Layout.fillWidth:true;model:(dialog.view.sessions || []).map(s=>s.name+(s.folder?" ("+s.folder+")":""))}
                            IconButton {symbol:"add";text:"Add";enabled:sessionChoice.count>0;onClicked:dialog.addSession((dialog.view.sessions || [])[sessionChoice.currentIndex].id)}
                            IconButton {symbol:"delete";text:"Clear";enabled:!!dialog.item && (dialog.item.sessions || []).length>0;onClicked:dialog.setField("sessions",[])}
                        }
                        PlainLabel {Layout.fillWidth:true;elide:Text.ElideRight;text:dialog.item && (dialog.item.sessions || []).length?(dialog.item.sessions || []).map(id=>dialog.sessionName(id)).join(", "):"No single sessions."}
                        RowLayout {
                            PlainLabel {text:"Held by"}
                            UiTextField {id:ruleCheck;objectName:"GuideRuleCheck";Layout.fillWidth:true;maximumLength:200;placeholderText:"The approval-list entry or risk meter rule that enforces it (optional)";onTextEdited:dialog.setField("check",text)}
                        }
                    }
                }
            }
            ColumnLayout {
                spacing:6
                RowLayout {
                    PlainLabel {text:"What an agent receives for"}
                    UiComboBox {id:previewSession;objectName:"GuidePreviewSession";Layout.preferredWidth:300;model:["Everything (any tab)"].concat((dialog.view.sessions || []).map(s=>s.name+(s.folder?" ("+s.folder+")":"")));onActivated:dialog.refreshPreview()}
                    UiCheckBox {id:previewShort;text:"The short form given at connection";onToggled:dialog.refreshPreview()}
                    Item {Layout.fillWidth:true}
                }
                ScrollView {Layout.fillWidth:true;Layout.fillHeight:true
                    GuideText {objectName:"GuidePreview";readOnly:true;wrapMode:TextEdit.Wrap;text:dialog.previewText}}
            }
        }
        PlainLabel {Layout.fillWidth:true;visible:dialog.problem.length>0;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#e07070");text:dialog.problem}
        PlainLabel {Layout.fillWidth:true;visible:dialog.notice.length>0 && !dialog.problem.length;wrapMode:Text.WordWrap;text:dialog.notice}
        RowLayout {
            spacing:6
            UiComboBox {id:templateChoice;Layout.preferredWidth:200;model:dialog.view.templates || []}
            IconButton {objectName:"GuideTemplate";symbol:"add";text:"Add template";onClicked:dialog.addTemplate(templateChoice.currentText)}
            IconButton {symbol:"download";text:"Import…";onClicked:importFile.open()}
            IconButton {symbol:"export";text:"Export…";onClicked:exportFile.open()}
            PlainLabel {Layout.fillWidth:true;horizontalAlignment:Text.AlignRight;text:dialog.dirty?"Not saved":"Version "+(dialog.view.version || "")}
            IconButton {objectName:"GuideSave";symbol:"accept";text:"Save";onClicked:dialog.saveGuide()}
            IconButton {symbol:"cancel";text:"Close";onClicked:{if(dialog.dirty)discardDialog.open();else dialog.close()}}
        }
    }
    UiFileDialog {id:importFile;title:"Import an agent guide";nameFilters:["Agent guides (*.json)","All files (*)"];onAccepted:dialog.importFrom(dialog.manager.local_file_path(selectedFile))}
    UiFileDialog {id:exportFile;title:"Export the agent guide";fileMode:2;defaultSuffix:"json";nameFilters:["Agent guides (*.json)"];onAccepted:dialog.exportTo(dialog.manager.local_file_path(selectedFile))}
    UiFileDialog {id:documentFile;title:"A document for agents";nameFilters:["Text (*.txt *.md)","All files (*)"];onAccepted:{docPath.text=dialog.manager.local_file_path(selectedFile);dialog.setField("path",docPath.text)}}
    UiDialog {id:discardDialog;parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;title:"Discard the changes?";standardButtons:Dialog.Yes|Dialog.No
        PlainLabel {text:"The guide has changes that are not saved."}
        onAccepted:dialog.close()}
}
