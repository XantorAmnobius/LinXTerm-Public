import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Dialogs as NativeDialogs
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

UiDialog {
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    component HelpText: PlainLabel { wrapMode:Text.WordWrap; Layout.fillWidth:true; color:AppStyle.Theme.color("#aaaaaa"); font.pixelSize:AppStyle.Typography.px(11) }
    component SettingsPage: ScrollView {
        id:pageScroll
        default property alias pageContent:pageColumn.data
        Layout.fillWidth:true; Layout.fillHeight:true; Layout.minimumHeight:0
        clip:true; contentWidth:availableWidth
        ColumnLayout { id:pageColumn; width:pageScroll.availableWidth; spacing:AppStyle.Density.gap }
    }
    id:config; modal:true; anchors.centerIn:parent
    width:Math.min(parent.width-40,900); height:Math.min(parent.height-40,630)
    title:"LinXTerm Configuration"; standardButtons:Dialog.NoButton
    property var preferences:({})
    property var defaults:({})
    property var previousPreferences: null
    property string reviewMessage:""
    property string dataDirectory:""
    property var sharedLists:[]
    property string error:""
    property var toolbarItems:[]
    property var rdpScales:[0]
    property var rdpLayouts:[{id:"",name:"As this computer"}]
    readonly property var soundModes:["local","remote","off"]
    readonly property var ftpModes:["explicit","implicit","none"]
    readonly property var vncPointers:[{id:"dot",text:"Dot"},{id:"crosshair",text:"Crosshair"},{id:"arrow",text:"Arrow"},{id:"none",text:"None: only the desktop's own"}]
    function vncPointerText(id){const p=vncPointers.find(p=>p.id===id) || vncPointers[0];return p.id==="none"?"None":p.text}
    property int toolbarSelection:-1
    readonly property var textModes:["native","native_default","qt"]
    // How the window is drawn, as found when LinXTerm started, and the choices for next time.
    property var drawing:({})
    // Themes: the window's actions, the installed themes and what an import or removal said.
    property var act:null
    /// How the built-in browser's proxies stand; set by the window.
    property var proxyStatus:null
    readonly property var proxyKinds:["","socks5","socks4","http"]
    // Whether this LinXTerm knows where its updates are published; without that both fields are needed.
    property bool updatesBuiltIn:false
    // From the Microsoft Store: it updates LinXTerm, and Windows deletes the app's data folder with it.
    property bool fromStore:false
    property bool dataGoes:false
    property string proxyNote:""
    function refreshProxyNote(){
        const r=proxyStatus?proxyStatus():null
        if(!r || !r.ok){proxyNote="";return}
        const v=r.value,routes=v.sessions.length
        const routed=routes?" "+routes+(routes===1?" browser session has":" browser sessions have")+" a proxy of its own.":""
        proxyNote=v.running?"LinXTerm's router carries the built-in browser's pages: "+(v.status.through_sessions+v.status.through_browser_proxy)+" connections through proxies so far, "+v.status.direct+" straight."+routed+(v.status.error?" Last problem: "+v.status.error:"")
            :v.restart_needed?"Restart LinXTerm for the built-in browser to use proxies: its router starts with LinXTerm, once a proxy is chosen."+routed
            :"No proxy is chosen: the built-in browser connects straight."
    }
    property var copyText:null
    property var themes:[]
    property string themeMessage:""
    property bool themeFailed:false
    property string safeStart:""
    readonly property var themeIds:[""].concat(themes.map(t=>t.id))
    readonly property var chosenTheme:themes.find(t=>t.id===themeIds[themeChoice.currentIndex]) || null
    function loadThemes(select){
        if(!act)return
        const r=act("theme_list",{})
        if(!r.ok)return
        themes=r.value.themes;safeStart=r.value.safe_start || ""
        themeChoice.currentIndex=Math.max(0,themeIds.indexOf(select))
    }
    function importTheme(path){
        const r=act("theme_import",{path:path})
        themeFailed=!r.ok;themeMessage=r.ok?"Imported. Choose OK to use it.":r.error
        if(r.ok)loadThemes(r.value.id)
        return r.ok
    }
    function removeTheme(){
        const id=themeIds[themeChoice.currentIndex]
        const r=act("theme_remove",{id:id})
        themeFailed=!r.ok;themeMessage=r.ok?"Removed.":r.error
        if(r.ok)loadThemes(preferences.theme===id?"":preferences.theme || "")
        return r.ok
    }
    readonly property var drawingModes:["automatic","graphics","software"]
    function drawingNow(){
        const d=drawing
        if(!d.api)return ""
        if(d.graphics)return "Now drawing with the graphics card ("+d.api+(d.device?", "+d.device:"")+")."
        if(!d.available)return "Now drawing in software: no graphics card was found"+(d.device?" ("+d.device+" draws in software)":"")+"."
        if(d.choice==="software")return "Now drawing in software, as chosen."
        if(d.kind==="virtual" && d.choice==="automatic")return "Now drawing in software. A virtual graphics card was found ("+d.device+"): Automatic does not use one, because browser pages can stay empty on them. Choose Graphics card to try it."
        return "Now drawing in software, because the QT_QUICK_BACKEND setting on this computer asks for it."
    }
    function chooseUiFont(family,size,weight,italic,rendering){uiFamily.currentIndex=AppStyle.Typography.families.indexOf(family);uiFamily.editText=family;uiSize.value=size;uiWeight.currentIndex=weight/100-1;uiItalic.checked=italic;uiRendering.currentIndex=textModes.indexOf(rendering)}
    function fontDraft(){return {ui_font_family:uiFamily.editText.trim(),ui_font_size:uiSize.value,ui_font_weight:(uiWeight.currentIndex+1)*100,ui_font_italic:uiItalic.checked,ui_text_rendering:textModes[uiRendering.currentIndex]}}
    function fontFor(rendering){return Qt.font({family:AppStyle.Typography.resolve(uiFamily.editText.trim()),pixelSize:Math.max(10,uiSize.value || 12),weight:uiWeight.currentIndex>=0?(uiWeight.currentIndex+1)*100:400,italic:uiItalic.checked,hintingPreference:rendering==="native"?Font.PreferFullHinting:Font.PreferDefaultHinting})}
    readonly property var toolNames:({session:"Session",terminal:"Terminal",rdp:"RDP",tools:"Tools",sessions:"Sessions",view:"View",split:"Split",multiexec:"MultiExec",tunnel:"Tunneling",packages:"Packages",settings:"Settings",help:"Help",
        "new-telnet":"Telnet","new-rlogin":"Rlogin","new-rsh":"Rsh","new-xdmcp":"XDMCP","new-vnc":"VNC","new-ftp":"FTP","new-sftp":"SFTP","new-serial":"Serial","new-file":"File","new-shell":"Shell","new-browser":"Browser","new-mosh":"Mosh","new-s3":"S3","new-wsl":"WSL","new-database":"Database",
        workspaces:"Workspaces",lock:"Lock","vpn":"VPN","theme-builder":"Theme builder",reports:"Reports",macros:"Macros",transfers:"Transfers","network-tools":"Network tools","local-servers":"Local servers","agent-access":"Agent access",approvals:"Approvals",fullscreen:"Fullscreen","close-all":"Close all"})
    // The symbol each button shows where its name is not a symbol of its own.
    readonly property var toolIcons:({"new-telnet":"telnet","new-rlogin":"telnet","new-rsh":"terminal","new-xdmcp":"xserver","new-vnc":"vnc","new-ftp":"globe","new-sftp":"transfer","new-serial":"serial","new-file":"files","new-shell":"terminal","new-browser":"globe","new-mosh":"mosh","new-s3":"packages","new-wsl":"wsl","new-database":"database",
        workspaces:"tabs-left",lock:"key","theme-builder":"palette",reports:"chart",macros:"macro","network-tools":"network","local-servers":"servers","agent-access":"connect",approvals:"accept","close-all":"close"})
    // What a button does, for its tooltip and the list in Settings.
    readonly property var toolHints:({"new-telnet":"New Telnet session","new-rlogin":"New Rlogin session","new-rsh":"New Rsh session","new-xdmcp":"New XDMCP session","new-vnc":"New VNC session","new-ftp":"New FTP session","new-sftp":"New SFTP session","new-serial":"New serial session","new-file":"New File tab: two file panes","new-shell":"New shell session","new-browser":"New browser session","new-mosh":"New Mosh session","new-s3":"New Amazon S3 session","new-wsl":"New WSL session","new-database":"New database session",
        workspaces:"Switch to a workspace, or manage them",lock:"Lock LinXTerm","vpn":"VPN connections","theme-builder":"Make a theme in the theme builder",reports:"Reports and alerts",macros:"Saved macros","transfers":"Transfer history","network-tools":"Port verify, name lookup, ping, trace route and Wake on LAN","local-servers":"Local HTTP, TFTP, FTP, SSH and Telnet servers","agent-access":"What AI agents may do","approvals":"Approval rules for AI agents",fullscreen:"Fullscreen on or off","close-all":"Close every open tab, in every window"})
    function toolIcon(id){return toolIcons[id] || id}
    signal saveRequested(var settings)
    signal lockRequested()
    // The theme and look chosen, put on at once without closing.
    signal applyRequested(var settings)
    readonly property bool themeChanged:(themeIds[themeChoice.currentIndex] || "")!==(preferences.theme || "") || ["","dark","light"][appearanceChoice.currentIndex]!==(preferences.appearance || "")
    function applyTheme(){applyRequested(Object.assign({},preferences,{theme:themeIds[themeChoice.currentIndex] || "",appearance:["","dark","light"][appearanceChoice.currentIndex]}))}
    /// Making a theme, from nothing or from a copy of one (its id).
    signal themeBuilderRequested(string fromId, bool edit)
    signal exportRequested()
    signal importRequested()
    signal passwordsRequested()
    signal identitiesRequested()
    function reviewPrevious() {
        if(previousPreferences!==null)
            edit(previousPreferences,tabs.currentIndex,"Reviewing the preferences saved before the last Configuration change. OK restores them.")
    }
    property var schemes:[]
    // The sixteen colours being edited: the scheme's own until one is changed.
    property var paletteDraft:[]
    readonly property var schemePalette:schemes.length ? schemes[Math.max(0,colorScheme.currentIndex)].palette : []
    readonly property var shownPalette:paletteDraft.length===16 ? paletteDraft : schemePalette
    NativeDialogs.ColorDialog { id:paletteChooser; property int index:0; title:"Terminal colour "+(index+1)
        onAccepted:{const next=config.shownPalette.slice();const c=selectedColor;next[index]="#"+[c.r,c.g,c.b].map(v=>Math.round(v*255).toString(16).padStart(2,"0")).join("");config.paletteDraft=next} }
    property var localPath:function(url){return url}
    UiFileDialog { id:themeExportChooser; title:"Export the theme"; fileMode:NativeDialogs.FileDialog.SaveFile; nameFilters:["LinXTerm themes (*.zip)"]; defaultSuffix:"zip"
        onAccepted:{const r=config.act("theme_export",{id:config.chosenTheme.id,path:config.localPath(selectedFile.toString())});config.themeFailed=!r.ok;config.themeMessage=r.ok?"Exported to "+r.value.path:r.error} }
    UiFolderDialog { id:themeFolderChooser; title:"Import a theme folder"; onAccepted:config.importTheme(config.localPath(selectedFolder.toString())) }
    UiFileDialog { id:themeZipChooser; title:"Import a theme"; fileMode:NativeDialogs.FileDialog.OpenFile; nameFilters:["LinXTerm themes (*.zip)"]; onAccepted:config.importTheme(config.localPath(selectedFile.toString())) }
    UiFolderDialog { id:logFolderChooser; title:"Choose a folder for terminal logs"; onAccepted:logFolder.text=config.localPath(selectedFolder.toString()) }
    // Its palette is the window's, from LinXTerm's theme.
    function edit(settings,page,message) {
        if(page !== undefined) tabs.currentIndex=page
        preferences=JSON.parse(JSON.stringify(settings)); error=""; reviewMessage=message || ""
        family.text=settings.font_family; fontSize.value=settings.font_size
        foreground.text=settings.foreground; backgroundColor.text=settings.background
        backspace.checked=settings.backspace_ctrl_h; captions.checked=settings.toolbar_captions
        altMeta.checked=settings.alt_meta===true; keypadApplication.checked=settings.keypad_application===true
        separators.text=settings.word_separators===undefined?" \t'\"()[]{}<>,;|`":settings.word_separators
        paletteDraft=(settings.palette || []).slice()
        showSidebar.checked=settings.sidebar_visible; sidebarSize.value=settings.sidebar_width
        rightPaste.checked=settings.right_click_paste; warnPaste.checked=settings.warn_multiline_paste; bracketedPaste.checked=settings.bracketed_paste===true
        autoCopy.checked=settings.auto_copy_selection;
        colorScheme.currentIndex=Math.max(0,schemes.findIndex(s=>s.id===(settings.color_scheme || "linxterm")));
        scrollbackLines.value=settings.scrollback_lines===undefined?10000:settings.scrollback_lines; pasteDelay.value=settings.paste_delay_ms || 0;
        logFolder.text=settings.log_folder || ""; logAll.checked=!!settings.log_all_terminals;
        mouseReporting.checked=settings.mouse_reporting!==false; confirmExit.checked=settings.confirm_exit; reopenOffer.checked=settings.reopen_offer!==false; slideWorkspaces.checked=settings.slide_workspaces!==false
        pinFullscreenBar.checked=settings.fullscreen_bar_pinned===true
        defaultRdpClipboard.checked=settings.rdp_clipboard_default!==false
        defaultRdpResize.checked=settings.rdp_dynamic_resolution_default!==false
        defaultRdpScale.currentIndex=Math.max(0,config.rdpScales.indexOf(settings.rdp_remote_scale_default || 0))
        defaultRdpKeyboard.currentIndex=Math.max(0,config.rdpLayouts.findIndex(l=>l.id===(settings.rdp_keyboard_layout_default || "")))
        { const d=settings.rdp_devices_default || {}; defaultRdpSound.currentIndex=Math.max(0,config.soundModes.indexOf(d.audio || "local")); defaultRdpMicrophone.checked=d.microphone===true; defaultRdpPrinters.checked=d.printers===true; defaultRdpCards.checked=d.smart_cards===true }
        defaultRdpFiles.checked=settings.rdp_file_helper_default===true
        defaultFtpSecurity.currentIndex=Math.max(0,config.ftpModes.indexOf(settings.ftp_security_default || "explicit"))
        defaultSerialBaud.value=settings.serial_baud_default || 9600
        defaultVncViewOnly.checked=settings.vnc_view_only_default===true
        vncPointer.currentIndex=Math.max(0,config.vncPointers.findIndex(p=>p.id===settings.vnc_pointer))
        sshForwardAgent.checked=settings.ssh_forward_agent===true
        confirmTab.checked=settings.confirm_tab_close; sshUser.text=settings.ssh_default_username || ""
        sshKeepalive.value=settings.ssh_keepalive || 15; sshKeepaliveOn.checked=settings.ssh_keepalive_off!==true; sshCompression.checked=settings.ssh_compression
        sshTimeout.value=settings.ssh_connect_timeout || 0
        const retry=settings.reconnect_default || {}
        defaultReconnect.checked=retry.enabled!==false
        defaultRetryDelay.value=retry.delay_seconds || 5
        defaultRetryLimit.value=retry.max_attempts || 0
        x11Forward.checked=settings.ssh_forward_x11; x11Allowed.checked=settings.x11_allowed===true; fileConnections.value=settings.file_connections || 16; listedItems.value=settings.listed_items===undefined?20000:settings.listed_items
        sharedLists=(settings.shared_sessions || []).map(l=>({name:l.name,path:l.path}))
        { const u=settings.updates || {}; updateAddress.text=u.address || ""; updateKey.text=u.key || ""; updateAtStart.checked=u.check_at_start===true;const known=config.act?config.act("update_status",{}):null;config.updatesBuiltIn=!!known && known.ok && known.value.built_in===true;config.fromStore=!!known && known.ok && known.value.store===true;config.dataGoes=!!known && known.ok && known.value.data_goes===true; reportPage.text=settings.report_page || "" }
        numbers.checked=settings.tab_numbers; closeButtons.checked=settings.tab_close_buttons
        menuVisible.checked=settings.menu_visible; toolbarVisible.checked=settings.toolbar_visible
        toolbarItems=(settings.toolbar_order || []).slice(); toolbarSelection=-1
        newTabAction.currentIndex=["menu","terminal","session"].indexOf(settings.new_tab_action || "menu")
        closeLast.checked=settings.close_last_tab_exits
        passwordPolicy.currentIndex=["ask","always","never"].indexOf(settings.password_policy || "ask")
        monitoringDefault.checked=settings.monitoring_default===true
        densityPreset.currentIndex=["compact","balanced","roomy","custom"].indexOf(settings.control_density || "balanced")
        controlHeight.value=settings.control_height || 28; checkSize.value=settings.checkbox_size || 18; controlPadding.value=settings.control_padding || 8
        chooseUiFont(settings.ui_font_family || "",settings.ui_font_size || 12,settings.ui_font_weight || 400,!!settings.ui_font_italic,settings.ui_text_rendering || "native")
        drawingChoice.currentIndex=Math.max(0,drawingModes.indexOf(settings.drawing || "automatic"))
        { const p=settings.browser_proxy || null; browserProxyKind.currentIndex=p?Math.max(0,proxyKinds.indexOf(p.kind)):0; browserProxyHost.text=p?p.host:""; browserProxyPort.text=p?String(p.port):""; refreshProxyNote() }
        appearanceChoice.currentIndex=Math.max(0,["","dark","light"].indexOf(settings.appearance || ""))
        { const chosen=(settings.progress_color || "").toLowerCase(),at=config.progressColours.findIndex(c=>c.value===chosen); progressChoice.currentIndex=at>=0?at:config.progressColours.length-1; progressCustom.text=at>=0?"":chosen }
        themeMessage="";loadThemes(settings.theme || "")
        open()
    }
    function collect() {
        return Object.assign({},preferences,fontDraft(),{progress_color:progressValue(),drawing:drawingModes[drawingChoice.currentIndex],appearance:["","dark","light"][appearanceChoice.currentIndex],theme:themeIds[themeChoice.currentIndex] || "",font_family:family.text.trim(),font_size:fontSize.value,foreground:foreground.text,background:backgroundColor.text,
            backspace_ctrl_h:backspace.checked,alt_meta:altMeta.checked,keypad_application:keypadApplication.checked,word_separators:separators.text,palette:paletteDraft.length===16?paletteDraft:[],sidebar_width:sidebarSize.value,sidebar_visible:showSidebar.checked,toolbar_captions:captions.checked,
            right_click_paste:rightPaste.checked,warn_multiline_paste:warnPaste.checked,bracketed_paste:bracketedPaste.checked,auto_copy_selection:autoCopy.checked,color_scheme:schemes[colorScheme.currentIndex].id,scrollback_lines:scrollbackLines.value,paste_delay_ms:pasteDelay.value,log_folder:logFolder.text.trim(),log_all_terminals:logAll.checked,mouse_reporting:mouseReporting.checked,reopen_offer:reopenOffer.checked,slide_workspaces:slideWorkspaces.checked,confirm_exit:confirmExit.checked,confirm_tab_close:confirmTab.checked,
            ssh_default_username:sshUser.text.trim(),ssh_keepalive:sshKeepalive.value===15?0:sshKeepalive.value,ssh_keepalive_off:!sshKeepaliveOn.checked,ssh_connect_timeout:sshTimeout.value,ssh_compression:sshCompression.checked,ssh_forward_x11:x11Forward.checked,x11_allowed:x11Allowed.checked,file_connections:fileConnections.value,listed_items:listedItems.value,updates:{address:updateAddress.text.trim(),key:updateKey.text.trim(),check_at_start:updateAtStart.checked && updateAtStart.enabled},report_page:reportPage.text.trim(),shared_sessions:sharedLists.filter(l=>l.name.trim()!=="" || l.path.trim()!=="").map(l=>({name:l.name.trim(),path:l.path.trim()})),
            reconnect_default:{enabled:defaultReconnect.checked,delay_seconds:defaultRetryDelay.value,max_attempts:defaultRetryLimit.value},
            rdp_clipboard_default:defaultRdpClipboard.checked,rdp_dynamic_resolution_default:defaultRdpResize.checked,
            rdp_remote_scale_default:config.rdpScales[defaultRdpScale.currentIndex] || 0,rdp_keyboard_layout_default:config.rdpLayouts[defaultRdpKeyboard.currentIndex].id,
            rdp_devices_default:{audio:config.soundModes[defaultRdpSound.currentIndex],microphone:defaultRdpMicrophone.checked,printers:defaultRdpPrinters.checked,smart_cards:defaultRdpCards.checked},
            rdp_file_helper_default:defaultRdpFiles.checked,ftp_security_default:config.ftpModes[defaultFtpSecurity.currentIndex],serial_baud_default:defaultSerialBaud.value,vnc_view_only_default:defaultVncViewOnly.checked,vnc_pointer:config.vncPointers[vncPointer.currentIndex].id,ssh_forward_agent:sshForwardAgent.checked,
            tab_numbers:numbers.checked,tab_close_buttons:closeButtons.checked,menu_visible:menuVisible.checked,toolbar_visible:toolbarVisible.checked,toolbar_order:toolbarItems,fullscreen_bar_pinned:pinFullscreenBar.checked,
            new_tab_action:["menu","terminal","session"][newTabAction.currentIndex],close_last_tab_exits:closeLast.checked,password_policy:["ask","always","never"][passwordPolicy.currentIndex],monitoring_default:monitoringDefault.checked,
            browser_proxy:browserProxyKind.currentIndex>0?{kind:proxyKinds[browserProxyKind.currentIndex],host:browserProxyHost.text.trim(),port:parseInt(browserProxyPort.text)||0}:null,
            control_density:["compact","balanced","roomy","custom"][densityPreset.currentIndex],control_height:controlHeight.value,checkbox_size:checkSize.value,control_padding:controlPadding.value})
    }
    // The theme's colour first, a few of LinXTerm's own, and one typed in.
    readonly property var progressColours:[{name:"The theme's colour",value:""},{name:"Blue",value:"#4a9ad4"},{name:"Green",value:"#4caf6e"},{name:"Orange",value:"#e08a3c"},{name:"Purple",value:"#9a6fd0"},{name:"Red",value:"#d9534f"},{name:"Teal",value:"#2fa7a0"},{name:"Your own",value:null}]
    function progressValue(){
        const choice=progressColours[progressChoice.currentIndex] || progressColours[0]
        if(choice.value!==null)return choice.value
        return /^#[0-9a-fA-F]{6}$/.test(progressCustom.text)?progressCustom.text.toLowerCase():""
    }
    function moveToolbar(offset) {
        const i=toolbarSelection,j=i+offset
        if(i<0 || j<0 || j>=toolbarItems.length) return
        const copy=toolbarItems.slice(),entry=copy.splice(i,1)[0];copy.splice(j,0,entry);toolbarItems=copy;toolbarSelection=j
    }
    contentItem:ColumnLayout {
        spacing:AppStyle.Density.gap
        HelpText { visible:config.reviewMessage.length>0; text:config.reviewMessage; color:AppStyle.Theme.color("#e0b26d") }
        TabBar { id:tabs; Layout.fillWidth:true; implicitWidth:700; implicitHeight:Math.max(32,AppStyle.Density.height+4)
            Repeater { model:[{name:"General",icon:"settings"},{name:"Terminal",icon:"terminal"},{name:"X11",icon:"xserver"},{name:"SSH",icon:"ssh"},{name:"Display",icon:"view"},{name:"Toolbar",icon:"tools"},{name:"Misc",icon:"system"},{name:"Security",icon:"key"}]
                delegate:IconTab { required property var modelData; text:modelData.name; symbol:modelData.icon; width:Math.floor((tabs.width-7*tabs.spacing)/8); height:tabs.implicitHeight; implicitHeight:tabs.implicitHeight; font.pixelSize:AppStyle.Typography.px(11); topPadding:0; bottomPadding:0 }
            }
        }
        StackLayout { currentIndex:tabs.currentIndex; Layout.fillWidth:true; Layout.fillHeight:true; Layout.minimumHeight:0
            SettingsPage {
                GroupBox { title:"Configuration and workspace"; Layout.fillWidth:true
                    ColumnLayout { anchors.fill:parent; spacing:10
                        HelpText { text:"Configuration applies to this user account. Sessions keep their own connection settings; macros are stored separately from configuration exports." }
                        PlainLabel { text:"Data folder" }
                        UiTextField { text:config.dataDirectory; Accessible.name:"Data folder"; readOnly:true; selectByMouse:true; Layout.fillWidth:true }
                        RowLayout {
                            IconButton { symbol:"export"; text:"Export configuration…"; onClicked:config.exportRequested() }
                            IconButton { symbol:"import"; text:"Import configuration…"; onClicked:config.importRequested() }
                        }
                        HelpText { objectName:"DataGoesWithApp"; visible:config.dataGoes; text:"Windows deletes this folder, with your sessions and settings, when you uninstall LinXTerm or reset it in Windows' Settings. To keep them, first use Export configuration here and Export all sessions in the Sessions menu, and save the files somewhere else. Saved passwords are not in those files." }
                        HelpText { text:"Export saves your applied preferences. Import opens a draft for review. Each time you apply a change here, LinXTerm keeps a copy of the preferences you had before." }
                    }
                }
                IconButton { symbol:"reconnect"; text:"Review previous preferences…"; enabled:config.previousPreferences!==null
                    onClicked:config.reviewPrevious() }
                IconButton { symbol:"reconnect"; text:"Restore preference defaults"
                    onClicked:config.edit(config.defaults,tabs.currentIndex,"Reviewing the built-in defaults. OK applies them.") }
                GroupBox {title:"Password management";Layout.fillWidth:true
                    ColumnLayout {anchors.fill:parent
                        RowLayout {PlainLabel {text:"Save session passwords"} UiComboBox {id:passwordPolicy;model:["Ask each time","Always","Never"]}}
                        IconButton {symbol:"key";text:"Saved passwords and master password…";onClicked:config.passwordsRequested()}
                        HelpText {text:"A password is saved only after signing in with it succeeds, in this computer's own vault: Windows Credential Manager, the Linux Secret Service or KWallet, or the Mac's Keychain. Ask offers a Remember password checkbox. Never uses connection-only memory. Passphrases and MFA replies are not saved. A locked or missing system vault leaves the password in memory only."}
                    }
                }
                Item { Layout.fillHeight:true }
            }
            ScrollView { id:terminalPreferences; Layout.minimumHeight:0; clip:true; contentWidth:availableWidth
              ColumnLayout { width:terminalPreferences.availableWidth; spacing:7
                GridLayout { columns:2; columnSpacing:20; rowSpacing:7; Layout.fillWidth:true
                    IconLabel { symbol:"font"; text:"Terminal font" } UiTextField { id:family; Layout.fillWidth:true; selectByMouse:true }
                    PlainLabel { text:"Default font size" } UiSpinBox { id:fontSize; from:9; to:28; value:14 }
                    IconLabel { symbol:"palette"; text:"Foreground (#RRGGBB)" } UiTextField { id:foreground; Layout.fillWidth:true; selectByMouse:true; maximumLength:7 }
                    PlainLabel { text:"Background (#RRGGBB)" } UiTextField { id:backgroundColor; Layout.fillWidth:true; selectByMouse:true; maximumLength:7 }
                    PlainLabel { text:"Color scheme" }
                    RowLayout { Layout.fillWidth:true; spacing:8
                        UiComboBox { id:colorScheme; Layout.preferredWidth:190; model:config.schemes.map(s=>s.name)
                            // Choosing a scheme sets its text and background, which can still be changed.
                            onActivated:{const s=config.schemes[currentIndex];foreground.text=s.foreground;backgroundColor.text=s.background;config.paletteDraft=[]} }
                        // Click a colour to change it; Reset gives back the scheme's own.
                        Row { spacing:1; Layout.fillWidth:true
                            Repeater { model:config.shownPalette
                                Rectangle { required property string modelData; required property int index; width:14; height:18; color:modelData; border.color:AppStyle.Theme.color("#808080"); border.width:config.paletteDraft.length===16 && config.paletteDraft[index]!==config.schemePalette[index]?1:0
                                    MouseArea { anchors.fill:parent; cursorShape:Qt.PointingHandCursor; onClicked:{paletteChooser.index=parent.index;paletteChooser.selectedColor=parent.modelData;paletteChooser.open()} }
                                    ToolTip.visible:paletteHover.hovered; ToolTip.text:"Colour "+(index+1)+": "+modelData
                                    HoverHandler { id:paletteHover } } }
                        }
                        UiToolButton { objectName:"paletteReset"; text:"Reset"; enabled:config.paletteDraft.length===16; onClicked:config.paletteDraft=[] }
                    }
                    PlainLabel { text:"Scrollback lines (new tabs)" } UiSpinBox { id:scrollbackLines; from:100; to:100000; stepSize:1000; editable:true; value:10000 }
                    PlainLabel { text:"Paste delay per line (ms)" } UiSpinBox { id:pasteDelay; from:0; to:2000; stepSize:50; editable:true; value:0 }
                    PlainLabel { text:"Log folder" }
                    RowLayout { Layout.fillWidth:true; spacing:6
                        UiTextField { id:logFolder; Layout.fillWidth:true; selectByMouse:true; placeholderText:"Asked for when you start a log" }
                        IconButton { symbol:"folder"; text:"Choose…"; onClicked:logFolderChooser.open() }
                    }
                }
                UiCheckBox { id:logAll; enabled:logFolder.text.trim().length>0; text:"Log every new terminal tab to this folder" }
                RowLayout { UiCheckBox { id:rightPaste; text:"Right-click pastes" } UiCheckBox { id:autoCopy; text:"Copy selection automatically" } }
                UiCheckBox { id:mouseReporting; text:"Programs can use the mouse (hold Shift to select)" }
                RowLayout { UiCheckBox { id:warnPaste; text:"Warn before multiline paste" } UiCheckBox { id:backspace; text:"Backspace sends ^H" } }
                // Off by default: Bash highlights a bracketed paste until Enter, which reads as a selection.
                UiCheckBox { id:bracketedPaste; objectName:"BracketedPaste"; text:"Bracketed paste (programs see a paste as one block; Bash highlights it)" }
                RowLayout { UiCheckBox { id:altMeta; text:"Alt sets the eighth bit (Meta)" } UiCheckBox { id:keypadApplication; text:"Keypad keys follow the program" } }
                RowLayout { Layout.fillWidth:true; spacing:8
                    PlainLabel { text:"Double-click word separators" }
                    UiTextField { id:separators; objectName:"wordSeparators"; Layout.fillWidth:true; selectByMouse:true; maximumLength:64; font.family:family.text }
                }
                RowLayout { UiCheckBox { id:confirmExit; text:"Confirm closing active sessions" } UiCheckBox { id:confirmTab; text:"Confirm closing a tab" } }
                UiCheckBox { id:reopenOffer; objectName:"reopenOffer"; text:"Offer to reopen the last workspace when LinXTerm starts" }
                UiCheckBox { id:slideWorkspaces; objectName:"slideWorkspaces"; text:"Slide the window across when switching workspaces" }
                Rectangle { Layout.fillWidth:true; Layout.preferredHeight:48; color:/^#[0-9a-fA-F]{6}$/.test(backgroundColor.text)?backgroundColor.text:AppStyle.Theme.color("#202020"); border.color:AppStyle.Theme.color("#666666")
                    PlainLabel { anchors.centerIn:parent; text:"user@host:~$ echo LinXTerm"; font.family:family.text; font.pixelSize:fontSize.value; color:/^#[0-9a-fA-F]{6}$/.test(foreground.text)?foreground.text:AppStyle.Theme.color("#dedede") }
                }
                HelpText { text:"Terminal tabs follow these font and color settings. In a saved session, you can set a different font size or color scheme. Scrollback and automatic logging apply when a tab opens." }
                Item { Layout.fillHeight:true }
              }
            }
            SettingsPage {
                GroupBox { title:"X11 forwarding"; Layout.fillWidth:true
                    ColumnLayout { anchors.fill:parent
                        UiCheckBox { id:x11Allowed; objectName:"x11Allowed"; text:"Allow X11 forwarding" }
                        HelpText { text:"Off by default. While it is off, no SSH session forwards X11, whatever the session or an imported one asks for: X11 forwarding lets the server reach this computer's display, so turn it on only when you use remote graphical programs." }
                        UiCheckBox { id:x11Forward; enabled:x11Allowed.checked; text:"Enable SSH X11 forwarding for new sessions" }
                        HelpText { text:"This requests OpenSSH -X when a new SSH session is created. An existing local X server and remote X11 support are required. Existing saved sessions keep their own setting." }
                    }
                }
                GroupBox { title:"Local X server"; Layout.fillWidth:true
                    ColumnLayout { anchors.fill:parent
                        UiCheckBox { text:"Start an integrated X server"; enabled:false }
                        HelpText { text:"LinXTerm does not yet include an X server. Display mode, OpenGL, clipboard and monitor settings will become available with that backend." }
                    }
                }
                Item { Layout.fillHeight:true }
            }
            SettingsPage {
                GroupBox { title:"Defaults for new SSH sessions"; Layout.fillWidth:true
                    GridLayout { anchors.fill:parent; columns:2; rowSpacing:12
                        IconLabel { symbol:"user"; text:"Default login" } UiTextField { id:sshUser; placeholderText:"Ask in the terminal"; maximumLength:256; Layout.fillWidth:true }
                        UiCheckBox { id:sshKeepaliveOn; objectName:"defaultKeepaliveOn"; text:"Keep connections alive every (seconds)"; checked:true } UiSpinBox { id:sshKeepalive; from:1; to:3600; value:15; editable:true; enabled:sshKeepaliveOn.checked }
                        IconLabel { symbol:"clock"; text:"Connection timeout (seconds)" } UiSpinBox { id:sshTimeout; from:0; to:600; editable:true }
                        UiCheckBox { id:sshCompression; text:"SSH compression"; Layout.columnSpan:2 }
                        UiCheckBox { id:sshForwardAgent; objectName:"defaultForwardAgent"; text:"Forward the SSH agent"; Layout.columnSpan:2 }
                    }
                }
                GroupBox { title:"File connections"; Layout.fillWidth:true
                    GridLayout { anchors.fill:parent; columns:2; rowSpacing:8
                        IconLabel { symbol:"transfer"; text:"Open at once" } UiSpinBox { id:fileConnections; objectName:"fileConnections"; from:1; to:64; value:16; editable:true }
                        HelpText { Layout.columnSpan:2; text:"File panels, File tabs and hosts carrying tunnels each hold one connection; an SSH tab's file panel counts too. Each takes memory and a sign-in on its server, so raise this only as far as you need." }
                        IconLabel { symbol:"folder"; text:"Most items in a folder" } UiSpinBox { id:listedItems; objectName:"listedItems"; from:0; to:10000000; stepSize:1000; value:20000; editable:true }
                        HelpText { Layout.columnSpan:2; text:"How many items a folder shows in the file panels, the local file list and the database tree; 0 shows every item. A remote folder with more is not listed, and says so; the local file list and the database tree show the first ones. Very large folders take memory and time to list."}
                    }
                }
                // Shared session lists: a team's sessions read from a file or folder.
                GroupBox { title:"Shared session lists"; Layout.fillWidth:true
                    ColumnLayout { anchors.fill:parent; spacing:6
                        Repeater { id:sharedRows; objectName:"sharedRows"; model:config.sharedLists.length
                            RowLayout { Layout.fillWidth:true
                                required property int index
                                UiTextField { objectName:"sharedName"+index; placeholderText:"Name"; Layout.preferredWidth:140; maximumLength:60; text:config.sharedLists[index].name; onTextEdited:config.sharedLists[index].name=text; Accessible.name:"Shared list name" }
                                UiTextField { objectName:"sharedPath"+index; placeholderText:"File, or folder holding linxterm-sessions.json"; Layout.fillWidth:true; text:config.sharedLists[index].path; onTextEdited:config.sharedLists[index].path=text; Accessible.name:"Shared list file or folder" }
                                IconButton { symbol:"delete"; text:"Remove"; onClicked:{const l=config.sharedLists.slice();l.splice(index,1);config.sharedLists=l} }
                            }
                        }
                        IconButton { objectName:"sharedAdd"; symbol:"add"; text:"Add a shared list"; enabled:config.sharedLists.length<16; onClicked:config.sharedLists=config.sharedLists.concat([{name:"",path:""}]) }
                        HelpText { Layout.fillWidth:true; text:"Each list is a session file exported from LinXTerm (Sessions, Export) on a shared or synchronised folder. Its sessions appear under Shared in the sidebar and are only read here: changing one saves your own copy. Session files hold no passwords, so each person signs in as themself." }
                    }
                }
                IconButton { symbol:"user"; text:"Saved identities…"; onClicked:config.identitiesRequested() }
                HelpText { text:"New SSH sessions and Quick connect start with these settings. Keeping a connection alive stops firewalls and VPNs from forgetting a quiet terminal, and notices a lost one after about four intervals; without it, your own SSH configuration decides. A connection timeout of zero lets OpenSSH choose. Host-key checks and authentication are handled by OpenSSH." }
                GroupBox { title:"Remote browser and monitoring"; Layout.fillWidth:true
                    ColumnLayout { anchors.fill:parent
                        UiCheckBox { text:"Start graphical SSH browser automatically"; enabled:false }
                        UiCheckBox { id:monitoringDefault; objectName:"monitoringDefault"; text:"Start remote monitoring for systems not connected before" }
                        HelpText { text:"SFTP starts after SSH sign-in. Turning Remote monitoring on or off in the file panel is remembered for that user, host and port, and wins over this choice next time. Terminal-folder following is chosen per connection." }
                    }
                }
                Item { Layout.fillHeight:true }
            }
            SettingsPage {
                GroupBox {title:"Interface font";Layout.fillWidth:true
                    ColumnLayout {anchors.fill:parent;spacing:AppStyle.Density.gap
                        UiComboBox {id:uiFamily;editable:true;model:AppStyle.Typography.families;Layout.fillWidth:true;placeholderText:"Platform default ("+AppStyle.Typography.catalog.default_family+")"}
                        HelpText {text:"Type or select any installed font. Leave the name empty to use the platform default."}
                        RowLayout {Layout.fillWidth:true
                            PlainLabel {text:"Size"} UiSpinBox {id:uiSize;from:10;to:22;editable:true}
                            UiComboBox {id:uiWeight;nearLabel:"Weight";model:["Thin","Extra light","Light","Regular","Medium","Semibold","Bold","Extra bold","Black"];Layout.fillWidth:true}
                            UiCheckBox {id:uiItalic;text:"Italic"}
                        }
                        UiComboBox {id:uiRendering;nearLabel:"Drawn as";model:["Native · pixel aligned","Native · system hinting","Qt · scalable"];Layout.fillWidth:true}
                        Rectangle {Layout.fillWidth:true;Layout.preferredHeight:Math.max(75,fontPreview.implicitHeight+20);color:AppStyle.Theme.color("#202020");border.color:AppStyle.Theme.color("#606060")
                            UiLabel {id:fontPreview;anchors.fill:parent;anchors.margins:10;text:"LinXTerm · Aa Bb Cc · 0123456789\nMenus, tabs and controls · café · 文件";wrapMode:Text.Wrap;font:config.fontFor(config.textModes[uiRendering.currentIndex]);renderType:uiRendering.currentIndex===2?Text.QtRendering:Text.NativeRendering}
                        }
                        HelpText {visible:!AppStyle.Typography.installed(uiFamily.editText.trim());text:"This font is not installed here. The preview uses "+AppStyle.Typography.catalog.default_family+"; the saved name is kept for other computers.";color:AppStyle.Theme.color("#e4b16b")}
                        IconButton {symbol:"reconnect";text:"Reset interface font";onClicked:config.chooseUiFont("",12,400,false,"native")}
                        HelpText {text:"Native pixel alignment can make small text crisper. Qt keeps text scalable. Font changes apply on OK; restart LinXTerm after changing the rendering option. Terminal and remote desktop text keep their own font settings."}
                        HelpText {text:"Install additional fonts in your operating system, then restart LinXTerm to refresh this list. Controls grow as needed to fit larger interface text."}
                    }
                }
                GroupBox {title:"Look";Layout.fillWidth:true
                    ColumnLayout {anchors.fill:parent;spacing:AppStyle.Density.gap
                        UiComboBox {id:appearanceChoice;objectName:"appearanceChoice";model:["Follow the system","Dark","Light"];Layout.fillWidth:true}
                        // The fill of progress bars, such as a copy's.
                        RowLayout {Layout.fillWidth:true
                            PlainLabel {text:"Progress bars"}
                            UiComboBox {id:progressChoice;objectName:"progressChoice";model:config.progressColours.map(c=>c.name);Layout.fillWidth:true}
                            UiTextField {id:progressCustom;objectName:"progressCustom";visible:progressChoice.currentIndex===config.progressColours.length-1;Layout.preferredWidth:90;maximumLength:7;placeholderText:"#4a9ad4";validator:RegularExpressionValidator {regularExpression:/#[0-9a-fA-F]{0,6}/}}
                            Rectangle {width:36;height:10;radius:5;color:config.progressValue().length?config.progressValue():AppStyle.Theme.progress;border.color:AppStyle.Theme.mid}
                        }
                        HelpText {objectName:"appearanceNow";text:AppStyle.Theme.custom?"Now drawn with the theme “"+AppStyle.Theme.custom.name+"”, which is based on the "+AppStyle.Theme.mode+" look.":"Now "+AppStyle.Theme.mode+(AppStyle.Theme.choice==="system"?", as the system is set.":", as chosen.")+" The terminal keeps its own colour scheme."}
                    }
                }
                GroupBox {title:"Theme";Layout.fillWidth:true
                    ColumnLayout {anchors.fill:parent;spacing:AppStyle.Density.gap
                        RowLayout {
                            Layout.fillWidth:true
                            UiComboBox {id:themeChoice;objectName:"themeChoice";Layout.fillWidth:true
                                model:["None: LinXTerm's own look"].concat(config.themes.map(t=>t.name+(t.built_in?"":" (imported)")+(t.author && !t.built_in?" by "+t.author:"")))}
                            IconButton {objectName:"themeApply";symbol:"accept";text:"Apply";enabled:config.themeChanged;onClicked:config.applyTheme()
                                ToolTip.visible:hovered;ToolTip.delay:800;ToolTip.text:"Draw LinXTerm with this theme and look now, keeping this window open"}
                            Repeater {
                                model:config.chosenTheme?["surface","text","accent","attention","danger","success"]:[]
                                Rectangle {required property string modelData;width:16;height:16;radius:3;color:config.chosenTheme.colours[modelData];border.color:AppStyle.Theme.edge
                                    ToolTip.visible:swatchMouse.containsMouse;ToolTip.text:modelData
                                    MouseArea {id:swatchMouse;anchors.fill:parent;hoverEnabled:true}}
                            }
                        }
                        RowLayout {
                            IconButton {objectName:"themeImportFolder";symbol:"folder";text:"Import a folder…";onClicked:themeFolderChooser.open()}
                            IconButton {objectName:"themeImportZip";symbol:"import";text:"Import a zip…";onClicked:themeZipChooser.open()}
                            IconButton {objectName:"themeRemove";symbol:"delete";text:"Remove";enabled:!!config.chosenTheme && !config.chosenTheme.built_in;onClicked:config.removeTheme()}
                        }
                        RowLayout {
                            IconButton {objectName:"themeMake";symbol:"add";text:"Make a theme…";onClicked:config.themeBuilderRequested("",false)}
                            IconButton {objectName:"themeEdit";symbol:"edit";text:"Edit…";enabled:!!config.chosenTheme && !config.chosenTheme.built_in;onClicked:config.themeBuilderRequested(config.chosenTheme.id,true)
                                ToolTip.visible:hovered && !!config.chosenTheme && config.chosenTheme.built_in;ToolTip.delay:500;ToolTip.text:"A built-in theme stays as it is: make a copy to change it"}
                            IconButton {objectName:"themeCopy";symbol:"duplicate";text:"Make a copy…";enabled:!!config.chosenTheme;onClicked:config.themeBuilderRequested(config.chosenTheme.id,false)}
                            IconButton {objectName:"themeExport";symbol:"export";text:"Export…";enabled:!!config.chosenTheme;onClicked:themeExportChooser.open()}
                        }
                        HelpText {visible:config.themeMessage.length>0;text:config.themeMessage;color:config.themeFailed?AppStyle.Theme.color("#f08a7a"):AppStyle.Theme.color("#c9b47a")}
                        HelpText {visible:config.safeStart.length>0;text:"This start leaves the theme out: "+config.safeStart;color:AppStyle.Theme.color("#e4b16b")}
                        HelpText {text:"A theme is a folder or zip with a theme.json and its pictures; nothing is fetched from the internet. After OK, LinXTerm asks whether to keep a new theme and goes back without an answer. If a theme makes LinXTerm hard to use, "+(Qt.platform.os==="windows"?"hold Shift while LinXTerm starts, or start it with --default-theme.":"start it from the menu's “LinXTerm (default theme)”, or with --default-theme.")}
                    }
                }
                GroupBox {title:"Drawing";Layout.fillWidth:true
                    ColumnLayout {anchors.fill:parent;spacing:AppStyle.Density.gap
                        UiComboBox {id:drawingChoice;objectName:"drawingChoice";enabled:config.drawing.available===true;model:["Automatic: the graphics card when one is found","Graphics card","Software"];Layout.fillWidth:true}
                        HelpText {objectName:"drawingNow";text:config.drawingNow()}
                        HelpText {visible:config.drawing.choice!==undefined && config.drawingModes[drawingChoice.currentIndex]!==config.drawing.choice;text:"Restart LinXTerm to draw this way.";color:AppStyle.Theme.color("#e4b16b")}
                        HelpText {text:"The graphics card draws the window, the terminal and remote desktops, and browser pages. Software drawing works everywhere and uses the processor instead."}
                    }
                }
                GroupBox { title:"Control size"; Layout.fillWidth:true
                    ColumnLayout { anchors.fill:parent; spacing:AppStyle.Density.gap
                        RowLayout { PlainLabel { text:"Preset" } UiComboBox {id:densityPreset;model:["Compact","Balanced","Roomy","Custom"]} }
                        UiTextField {id:densityPreview;placeholderText:"Current text-field size";readOnly:true;Layout.fillWidth:true}
                        HelpText {text:"Balanced uses smaller checkboxes and controls. Compact reduces spacing further. Terminal text keeps its own font size. Custom values use logical pixels and follow display scaling."}
                        GridLayout {columns:2;visible:densityPreset.currentIndex===3;columnSpacing:12;rowSpacing:AppStyle.Density.gap
                            PlainLabel {text:"Control height"} UiSpinBox {id:controlHeight;from:24;to:40;editable:true}
                            PlainLabel {text:"Checkbox size"} UiSpinBox {id:checkSize;from:14;to:Math.min(24,controlHeight.value-4);editable:true}
                            PlainLabel {text:"Horizontal padding"} UiSpinBox {id:controlPadding;from:4;to:14;editable:true}
                        }
                        HelpText {text:"Applies to buttons, checkboxes, radio buttons, text fields, numeric fields and lists. Navigation and file rows also follow the preset. OK applies; Cancel keeps current sizes."}
                    }
                }
                RowLayout { UiCheckBox { id:menuVisible; text:"Show menu bar" } UiCheckBox { id:toolbarVisible; text:"Show toolbar" } }
                UiCheckBox { id:pinFullscreenBar; text:"Keep the full-screen connection bar visible" }
                PlainLabel { text:"New RDP sessions"; font.bold:true }
                UiCheckBox { id:defaultRdpClipboard; text:"Share the clipboard by default" }
                UiCheckBox { id:defaultRdpResize; text:"Match the remote resolution to the tab by default" }
                GridLayout { columns:2; Layout.fillWidth:true; rowSpacing:AppStyle.Density.gap
                    PlainLabel { text:"Remote scale" } UiComboBox { id:defaultRdpScale; objectName:"defaultRdpScale"; Layout.fillWidth:true; model:config.rdpScales.map(s=>s?s+" %":"As this display") }
                    PlainLabel { text:"Keyboard layout" } UiComboBox { id:defaultRdpKeyboard; objectName:"defaultRdpKeyboard"; Layout.fillWidth:true; model:config.rdpLayouts.map(l=>l.name) }
                    PlainLabel { text:"Sound" } UiComboBox { id:defaultRdpSound; objectName:"defaultRdpSound"; Layout.fillWidth:true; model:["Play on this computer","Leave on the remote computer","Off"] }
                }
                RowLayout { UiCheckBox { id:defaultRdpMicrophone; text:"Microphone" } UiCheckBox { id:defaultRdpPrinters; text:"Printers" } UiCheckBox { id:defaultRdpCards; text:"Smart cards" } }
                UiCheckBox { id:defaultRdpFiles; text:"Offer the LinXTerm file helper" }
                HelpText { text:"Saved RDP sessions keep their own settings. These apply when you create a new session." }
                PlainLabel { text:"Other new sessions"; font.bold:true }
                GridLayout { columns:2; Layout.fillWidth:true; rowSpacing:AppStyle.Density.gap
                    PlainLabel { text:"FTP encryption" } UiComboBox { id:defaultFtpSecurity; objectName:"defaultFtpSecurity"; Layout.fillWidth:true; model:["Encrypted: FTPS, explicit","Encrypted: FTPS, implicit","Not encrypted"] }
                    PlainLabel { text:"Serial speed" } UiSpinBox { id:defaultSerialBaud; objectName:"defaultSerialBaud"; from:50; to:4000000; stepSize:100; editable:true; value:9600 }
                }
                UiCheckBox { id:defaultVncViewOnly; objectName:"defaultVncViewOnly"; text:"Open VNC sessions view only" }
                GridLayout { columns:2; Layout.fillWidth:true; rowSpacing:AppStyle.Density.gap
                    PlainLabel { text:"Pointer over VNC desktops" } UiComboBox { id:vncPointer; objectName:"vncPointerDefault"; Layout.fillWidth:true; model:config.vncPointers.map(p=>p.text) }
                }
                HelpText { text:"A VNC desktop usually shows a pointer of its own, so yours is a dot unless you choose another. This applies to open tabs too, and a saved VNC session can have its own." }
                RowLayout { UiCheckBox { id:numbers; text:"Show tab numbers" } UiCheckBox { id:closeButtons; text:"Show tab close buttons" } }
                UiCheckBox { id:showSidebar; text:"Show sidebar contents" }
                RowLayout { PlainLabel { text:"Sidebar width" } UiSpinBox { id:sidebarSize; from:190; to:1400; value:240; editable:true } PlainLabel { text:"pixels" } }
                HelpText { text:"Drag the sidebar divider to resize it; click its selected icon to collapse or restore it. Focus Quick connect and press Ctrl+Shift+P to open Configuration, even with the menu and toolbar hidden." }
                HelpText { text:"The dark palette uses medium grey for the selected tab and darker grey for other tabs." }
                Item { Layout.fillHeight:true }
            }
            SettingsPage {
                UiCheckBox { id:captions; text:"Toolbar buttons with captions" }
                HelpText { text:"Choose which toolbar buttons appear and their order. Besides the usual ones you can add a button for each kind of session, Workspaces, Lock, VPN, the theme builder, reports, macros, transfers, network tools, local servers, agent access, approval rules and fullscreen. X server, the risk meter and Exit stay at the right." }
                RowLayout { Layout.fillWidth:true; Layout.fillHeight:true
                    ListView { id:toolbarList; Layout.fillWidth:true; Layout.preferredHeight:Math.max(180,config.toolbarItems.length*(AppStyle.Density.rowHeight+2)); clip:true; model:config.toolbarItems; spacing:2
                        delegate:ItemDelegate { required property string modelData; required property int index; width:toolbarList.width; height:Math.max(29,AppStyle.Density.rowHeight); text:config.toolNames[modelData]; highlighted:index===config.toolbarSelection; background:Rectangle { color:parent.highlighted ? AppStyle.Theme.color("#3a4047") : parent.hovered ? AppStyle.Theme.color("#282c31") : AppStyle.Theme.color("#1b1d1f"); border.color:AppStyle.Theme.color("#363a3f") }
                            // Drawn as the toolbar draws it: Qt's icon slot on a list row drew these a few pixels wide.
                            contentItem:Row { spacing:8; Image { objectName:"toolbarRowIcon"; width:16; height:16; anchors.verticalCenter:parent.verticalCenter; source:AppStyle.Theme.icon(config.toolIcon(modelData)); sourceSize:Qt.size(32,32); fillMode:Image.PreserveAspectFit; smooth:true }
                                UiLabel { text:config.toolNames[modelData] || modelData; anchors.verticalCenter:parent.verticalCenter; textFormat:Text.PlainText } }
                            onClicked:config.toolbarSelection=index }
                    }
                    ColumnLayout {
                        IconButton { symbol:"insert-above"; text:"Up"; enabled:config.toolbarSelection>0; onClicked:config.moveToolbar(-1) }
                        IconButton { symbol:"insert-below"; text:"Down"; enabled:config.toolbarSelection>=0 && config.toolbarSelection<config.toolbarItems.length-1; onClicked:config.moveToolbar(1) }
                        IconButton { symbol:"delete"; text:"Remove"; enabled:config.toolbarSelection>=0; onClicked: { const copy=config.toolbarItems.slice();copy.splice(config.toolbarSelection,1);config.toolbarItems=copy;config.toolbarSelection=-1 } }
                        // Offered by name, with what each does.
                        UiComboBox { id:addTool; objectName:"toolbarAddChoice"; implicitWidth:200; textRole:"name"; valueRole:"id"
                            model:Object.keys(config.toolNames).filter(k=>!config.toolbarItems.includes(k)).map(k=>({id:k,name:config.toolNames[k]}))
                            displayText:count>0 ? currentText : "All buttons included"
                            ToolTip.visible:hovered && count>0; ToolTip.delay:600; ToolTip.text:config.toolHints[currentValue] || "" }
                        IconButton { objectName:"toolbarAdd"; symbol:"add"; text:"Add"; enabled:addTool.count>0; onClicked:config.toolbarItems=config.toolbarItems.concat([addTool.currentValue]) }
                        IconButton { symbol:"reconnect"; text:"Reset toolbar"; onClicked:config.toolbarItems=config.defaults.toolbar_order.slice() }
                    }
                }
            }
            SettingsPage {
                GroupBox { title:"Reconnect defaults for new SSH and RDP sessions"; Layout.fillWidth:true
                    ColumnLayout { anchors.fill:parent
                        UiCheckBox { id:defaultReconnect; text:"Reconnect after an established connection drops" }
                        RowLayout {
                            PlainLabel { text:"Retry delay (seconds)" }
                            UiSpinBox { id:defaultRetryDelay; from:2; to:300; editable:true; enabled:defaultReconnect.checked }
                            PlainLabel { text:"Attempts" }
                            UiSpinBox { id:defaultRetryLimit; from:0; to:100; editable:true; enabled:defaultReconnect.checked }
                        }
                        HelpText { text:"Zero attempts means retry until stopped. Existing sessions keep their own reconnect policy." }
                    }
                }
                GroupBox { title:"Built-in browser"; Layout.fillWidth:true
                    ColumnLayout { anchors.fill:parent; spacing:AppStyle.Density.gap
                        RowLayout { Layout.fillWidth:true
                            IconLabel { symbol:"network"; text:"Proxy for every page" }
                            UiComboBox { id:browserProxyKind; objectName:"browserProxyKind"; Layout.preferredWidth:110; model:["None","SOCKS5","SOCKS4","HTTP"] }
                            UiTextField { id:browserProxyHost; objectName:"browserProxyHost"; enabled:browserProxyKind.currentIndex>0; Layout.fillWidth:true; placeholderText:"Proxy host" }
                            UiTextField { id:browserProxyPort; objectName:"browserProxyPort"; enabled:browserProxyKind.currentIndex>0; Layout.preferredWidth:70; placeholderText:"Port"; validator:IntValidator { bottom:1; top:65535 } }
                        }
                        HelpText { text:"Pages of LinXTerm's own browser go through this proxy, apart from sites on this computer and browser sessions with a proxy of their own, which carries their site. A proxy that asks for a password cannot be used: pages have no one to ask." }
                        HelpText { objectName:"browserProxyNote"; text:config.proxyNote; visible:text.length>0 }
                    }
                }
                GroupBox { title:"Tab behaviour"; Layout.fillWidth:true
                    ColumnLayout { anchors.fill:parent; spacing:AppStyle.Density.gap
                        RowLayout { PlainLabel { text:"New-tab (+) button" } UiComboBox { id:newTabAction; model:["Show terminal/session menu","Start local terminal","New session"] } }
                        UiCheckBox { id:closeLast; text:"Exit LinXTerm when the last connection tab closes" }
                        HelpText { text:"LinXTerm starts on Home and never connects to a saved host automatically. New tabs are added after existing connection tabs." }
                    }
                }
                // Updates: where they are published and the key that signs them.
                GroupBox { title:"Updates"; visible:!config.fromStore; Layout.fillWidth:true
                    GridLayout { anchors.fill:parent; columns:2; rowSpacing:6
                        IconLabel { symbol:"globe"; text:"Manifest address" } UiTextField { id:updateAddress; objectName:"updateAddress"; placeholderText:config.updatesBuiltIn ? "Empty: the LinXTerm project's" : "https://…/linxterm-updates.json"; Layout.fillWidth:true }
                        IconLabel { symbol:"key"; text:"Signing key (Ed25519)" } UiTextField { id:updateKey; objectName:"updateKey"; placeholderText:config.updatesBuiltIn ? "Empty: the LinXTerm project's" : "Public key, base64 or hex"; Layout.fillWidth:true }
                        UiCheckBox { id:updateAtStart; objectName:"updateAtStart"; text:"Check for updates when LinXTerm starts"; Layout.columnSpan:2; enabled:config.updatesBuiltIn || (updateAddress.text.trim().length>0 && updateKey.text.trim().length>0) }
                        HelpText { Layout.columnSpan:2; text:(config.updatesBuiltIn ? "Leave both empty for the LinXTerm project's own updates. " : "")+"LinXTerm reads updates only from this address, and only when they are signed with this key; each download must match the SHA-256 the signed list gives. Without Check at start, LinXTerm connects only from Help › Check for updates. Installing is always your choice." }
                    }
                }
                // Problem reports: the page Help › Report a problem opens.
                GroupBox { title:"Problem reports"; Layout.fillWidth:true
                    GridLayout { anchors.fill:parent; columns:2; rowSpacing:6
                        IconLabel { symbol:"globe"; text:"Report page" } UiTextField { id:reportPage; objectName:"reportPage"; placeholderText:"Empty: the LinXTerm project's page"; Layout.fillWidth:true }
                        HelpText { Layout.columnSpan:2; text:"Help › Report a problem opens this page with LinXTerm's version and system filled in; a trace from Help › Record a trace is attached to it by you. LinXTerm sends nothing itself." }
                    }
                }
                HelpText { text:"Detached windows keep the same live connections. You can reopen the last workspace on startup, or save and reopen a named layout." }
                Item { Layout.fillHeight:true }
            }
            SettingsPage {
                SecuritySettings { id:securitySettings; Layout.fillWidth:true; act:function(name,payload){return config.act(name,payload)}; copyText:config.copyText; onLockRequested:{config.close();config.lockRequested()} }
                Item { Layout.fillHeight:true }
            }
        }
        PlainLabel { visible:config.error.length>0; text:config.error; color:AppStyle.Theme.color("#e0b26d"); wrapMode:Text.WordWrap; Layout.fillWidth:true }
        RowLayout { id:footerActions; Layout.alignment:Qt.AlignHCenter; spacing:30
            IconButton { symbol:"accept"; text:"OK"; onClicked:config.saveRequested(config.collect()) }
            IconButton { symbol:"cancel"; text:"Cancel"; onClicked:config.close() }
        }
    }
}
