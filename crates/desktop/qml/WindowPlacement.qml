import QtQuick
import QtQuick.Window

Item {
    id:placement
    required property var controller
    property bool initialized:false
    property bool transitioning:false
    property bool minimized:false
    property string mode:"windowed"
    property bool returnMaximized:false
    property var normal:({x:0,y:0,width:1360,height:850})
    // A Mac slides a window into and out of fullscreen, passes through other states on the way, and is done
    // after 1.2 seconds. Leaving goes straight to the state wanted: two requests in a row leave a small
    // window that counts as maximized.
    readonly property bool slides:Qt.platform.pluginName==="cocoa"
    function info(){return JSON.parse(controller.manager.window_info(controller.objectName))}
    function currentMode(){return controller.fullscreen?"fullscreen":controller.visibility===Window.Maximized || info().maximized?"maximized":"windowed"}
    function clamp(rect){
        const screen=info(),w=Math.max(controller.minimumWidth,Math.min(rect.width,screen.available_width || rect.width)),h=Math.max(controller.minimumHeight,Math.min(rect.height,screen.available_height || rect.height))
        const left=screen.available_x || 0,top=screen.available_y || 0
        return {width:w,height:h,x:Math.max(left,Math.min(rect.x,left+Math.max(0,(screen.available_width || w)-w))),y:Math.max(top,Math.min(rect.y,top+Math.max(0,(screen.available_height || h)-h)))}
    }
    function applyNormal(){controller.width=normal.width;controller.height=normal.height;controller.x=normal.x;controller.y=normal.y}
    function initialize(){
        const saved=controller.isPrimary?controller.workspaceData.window:null
        normal=saved?clamp(saved):{x:controller.x,y:controller.y,width:controller.width,height:controller.height}
        mode=saved?saved.mode:"windowed"
        returnMaximized=!!(saved && saved.return_maximized)
        // Switched to from another workspace: in its window's place, sliding in.
        const switching=controller.isPrimary?controller.workspace.switchIn:null
        if(switching){adopt(switching,false);controller.prepareSlide(switching)}
        applyNormal();initialized=true;transitioning=true
        if(mode==="maximized")controller.showMaximized();else if(mode==="fullscreen")controller.showFullScreen();else controller.showNormal()
        if(switching){controller.workspace.switchIn=null;controller.startSlide(switching)}
        settle.restart()
    }
    function observe(){
        if(controller.visibility===Window.Minimized)minimized=true
        if(initialized && !transitioning && !minimized){
            if(controller.visibility===Window.Maximized)mode="maximized"
            // With the green button or the Mac's own shortcut.
            else if(controller.fullscreen){if(slides && mode!=="fullscreen")returnMaximized=mode==="maximized";mode="fullscreen"}
            sample.restart()
        }
    }
    function capture(){
        if(!initialized || transitioning || minimized || !controller.visible || controller.visibility===Window.Minimized)return
        mode=currentMode()
        if(mode==="windowed")normal={x:controller.x,y:controller.y,width:controller.width,height:controller.height}
    }
    function persist(){
        if(!initialized || !controller.isPrimary)return
        capture()
        controller.action("window_layout",Object.assign({},normal,{mode:mode,return_maximized:returnMaximized}))
    }
    function toggle(){
        if(transitioning)return
        capture();transitioning=true
        if(controller.fullscreen){
            mode=returnMaximized?"maximized":"windowed"
            if(slides){if(returnMaximized)controller.showMaximized();else controller.showNormal();settle.restart()}
            else{controller.showNormal();restore.restart()}
        }
        else{returnMaximized=currentMode()==="maximized";mode="fullscreen";controller.showFullScreen();settle.restart()}
    }
    // The fullscreen bar's Minimize: the window comes back fullscreen.
    function minimize(){
        if(slides && controller.fullscreen){transitioning=true;settle.restart()}
        controller.showMinimized()
    }
    // Takes the place of the window of the workspace switched away from: its size when it was
    // windowed, otherwise its screen, keeping this window's own size to return to.
    function adopt(sw,show){
        if(sw.mode==="windowed")normal=clamp({x:sw.x,y:sw.y,width:sw.width,height:sw.height})
        else normal=clamp({x:Math.round(sw.x+sw.width/2-normal.width/2),y:Math.round(sw.y+sw.height/2-normal.height/2),width:normal.width,height:normal.height})
        mode=sw.mode
        if(!show)return
        applyNormal();minimized=false;transitioning=true
        if(mode==="fullscreen")controller.showFullScreen();else if(mode==="maximized")controller.showMaximized();else controller.showNormal()
        settle.restart()
    }
    function reveal(){
        if(!controller.visible || minimized || controller.visibility===Window.Minimized){
            minimized=false;transitioning=true
            if(mode==="fullscreen")controller.showFullScreen();else if(mode==="maximized")controller.showMaximized();else controller.showNormal()
            settle.restart()
        }
        controller.requestActivate()
    }
    Timer {id:restore;interval:1;onTriggered:{if(placement.mode==="maximized")placement.controller.showMaximized();else placement.applyNormal();settle.restart()}}
    Timer {id:settle;interval:placement.slides?1600:250;onTriggered:{placement.transitioning=false;if(placement.slides && placement.minimized && placement.controller.active)placement.minimized=false;placement.capture();placement.persist()}}
    Timer {id:sample;interval:200;onTriggered:{placement.capture();placement.persist()}}
    Connections {
        target:placement.controller
        function onVisibilityChanged(){placement.observe()}
        function onActiveChanged(){
            if(!placement.controller.active || !placement.minimized || (placement.slides && placement.transitioning))return
            // From a Mac's Dock a window that was fullscreen comes back as it was before that.
            if(placement.slides && placement.mode==="fullscreen" && !placement.controller.fullscreen){placement.reveal();return}
            placement.minimized=false;placement.observe()
        }
        function onXChanged(){placement.observe()}
        function onYChanged(){placement.observe()}
        function onWidthChanged(){placement.observe()}
        function onHeightChanged(){placement.observe()}
    }
}
