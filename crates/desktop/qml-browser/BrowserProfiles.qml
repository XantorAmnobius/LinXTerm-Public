import QtQuick
import QtWebEngine
import LinXTerm.Blocker 1.0

// Kept apart from the application's QML module and loaded only when a browser tab first needs it,
// so that LinXTerm starts without the engine. One of each profile serves every window.
QtObject {
    id:root
    property string storagePath:""
    signal downloadRequested(var download)
    // Qt adds its own name to what sites are told, and some treat that as a sign of automation.
    // Every profile also tells sites the languages this computer's user prefers, as browsers do: without it
    // no Accept-Language was sent at all and pages saw one language.
    function plainAgent(profile){profile.httpUserAgent=profile.httpUserAgent.replace(/ QtWebEngine\/[0-9.]+/,"");profile.httpAcceptLanguage=root.acceptLanguage(Qt.locale().uiLanguages)}
    /// The languages as browsers write them: each one, then its language without the region, falling in weight.
    function acceptLanguage(languages){
        const list=[]
        for(const raw of languages||[]){
            const tag=String(raw).replace(/_/g,"-").trim()
            if(!/^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$/.test(tag))continue
            if(!list.includes(tag))list.push(tag)
            const base=tag.split("-")[0]
            if(!list.includes(base) && !(languages||[]).slice(1).some(o=>String(o).replace(/_/g,"-")===base))list.push(base)
        }
        if(!list.length)list.push("en-US","en")
        return list.slice(0,10).map((t,i)=>i===0?t:t+";q="+Math.max(0.1,1-i/10).toFixed(1)).join(",")
    }
    // Nothing a page stores here outlasts this run of LinXTerm.
    readonly property WebEngineProfile privateProfile:WebEngineProfile {
        offTheRecord:true
        Component.onCompleted:root.plainAgent(this)
        onDownloadRequested:function(download){root.downloadRequested(download)}
    }
    property WebEngineProfile keptProfile:null
    readonly property Component keptFactory:Component {
        WebEngineProfile {
            storageName:"LinXTerm"
            offTheRecord:false
            persistentStoragePath:root.storagePath
            cachePath:root.storagePath+"/cache"
            persistentCookiesPolicy:WebEngineProfile.AllowPersistentCookies
            Component.onCompleted:root.plainAgent(this)
            onDownloadRequested:function(download){root.downloadRequested(download)}
        }
    }
    // ---- Extensions (Manifest V3), in the profile that keeps sign-ins. Qt 6.10 and later can run
    // them; one can be switched on only in a profile made by BrowserKeptProfile.qml.
    property bool keptModern:false
    /// The ids a person switched on, kept by LinXTerm across starts, and how it is told of a change.
    property var extensionsOn:[]
    property var remember:null
    property string extensionProblem:""
    signal extensionsChanged()
    /// An extension the engine finished adding, or why it could not.
    signal extensionInstalled(string id,string problem)
    /// The Chrome version of this engine, which the Chrome Web Store asks for.
    function chromeVersion(){const m=/Chrome\/([0-9.]+)/.exec(privateProfile.httpUserAgent);return m?m[1]:""}
    /// Updates waiting for their old version to go: id to the new version's folder.
    property var replacing:({})
    /// LinXTerm's own hook on the profile that runs extensions, applying their blocking rules.
    property var blocker:null
    readonly property Component blockerFactory:Component {BrowserBlocker {}}
    function extensionsAvailable(){profile(true);return keptModern && !!keptProfile.extensionManager}
    function extensions(){
        if(!extensionsAvailable())return []
        return keptProfile.extensionManager.extensions.filter(e=>e.isInstalled).map(e=>({id:e.id,name:e.name,description:e.description,on:e.isEnabled,popup:String(e.actionPopupUrl || ""),problem:e.error,path:e.path}))
    }
    function extension(id){return extensionsAvailable()?keptProfile.extensionManager.extensions.find(e=>e.id===id && e.isInstalled) || null:null}
    /// A folder or zip holding a Manifest V3 extension: copied into the profile, then switched on.
    function addExtension(path){
        extensionProblem=""
        if(!extensionsAvailable())return false
        keptProfile.extensionManager.installExtension(path);return true
    }
    function setExtension(id,on){
        const found=extension(id);if(!found)return false
        keptProfile.extensionManager.setExtensionEnabled(found,on)
        if(remember)remember(id,on)
        extensionsChanged();return true
    }
    /// An update: the old version goes, then the new one is added, and switched on as the old was.
    function replaceExtension(id,path){
        const found=extension(id);if(!found)return addExtension(path)
        const r=Object.assign({},replacing);r[id]=path;replacing=r
        keptProfile.extensionManager.uninstallExtension(found);return true
    }
    function removeExtension(id){
        const found=extension(id);if(!found)return false
        if(remember)remember(id,false)
        keptProfile.extensionManager.uninstallExtension(found);return true
    }
    function wireExtensions(manager){
        const again=function(e){if(e.isInstalled && !e.isEnabled && (e.error || "").length===0 && root.extensionsOn.includes(e.id))manager.setExtensionEnabled(e,true)}
        manager.installFinished.connect(function(e){
            if((e.error || "").length)root.extensionProblem=e.error
            else{manager.setExtensionEnabled(e,true);if(root.remember)root.remember(e.id,true)}
            root.extensionInstalled(e.id || "",e.error || "")
            root.extensionsChanged()
        })
        manager.loadFinished.connect(function(e){again(e);root.extensionsChanged()})
        manager.uninstallFinished.connect(function(e){
            if((e.error || "").length)root.extensionProblem=e.error
            const next=root.replacing[e.id]
            if(next){const r=Object.assign({},root.replacing);delete r[e.id];root.replacing=r;manager.installExtension(next)}
            root.extensionsChanged()
        })
        manager.unloadFinished.connect(function(e){root.extensionsChanged()})
        manager.extensions.forEach(again)
        root.extensionsChanged()
    }
    // ---- A session that tells sites it is another browser, by a person's choice in its settings,
    // for sites that refuse a browser built into another application. Each such choice has profiles
    // of its own, so its sign-ins stay apart; extensions do not run in them.
    readonly property int firefoxVersion:153
    property var others:({})
    readonly property Component otherPrivate:Component {WebEngineProfile {offTheRecord:true}}
    readonly property Component otherKept:Component {WebEngineProfile {offTheRecord:false;persistentCookiesPolicy:WebEngineProfile.AllowPersistentCookies}}
    function identify(made,identity){
        const own=made.httpUserAgent,hints=made.clientHints
        if(identity==="chrome"){
            // The user agent is already Chrome's but for the name of the make: that goes in the hints.
            // Chrome's version is the Chromium's that LinXTerm carries, as its hints already give it.
            if(hints){
                const now=hints.fullVersionList,version=now["Chromium"] || (own.match(/Chrome\/([0-9]+)/) || [0,"140"])[1]+".0.0.0"
                const other=Object.keys(now).find(k=>k!=="Chromium") || "Not=A?Brand"
                const list={};list[other]=now[other] || "24.0.0.0";list["Chromium"]=version;list["Google Chrome"]=version
                hints.fullVersionList=list
            }
        }else if(identity==="firefox"){
            // Firefox on the same system, which sends no client hints.
            const system=(own.match(/\(([^)]*)\)/) || [0,"Windows NT 10.0; Win64; x64"])[1]
            made.httpUserAgent="Mozilla/5.0 ("+system+"; rv:"+firefoxVersion+".0) Gecko/20100101 Firefox/"+firefoxVersion+".0"
            if(hints){hints.isAllClientHintsEnabled=false;hints.fullVersionList={};hints.fullVersion="";hints.platform="";hints.platformVersion="";hints.arch="";hints.bitness="";hints.model=""}
        }
    }
    function otherProfile(keep,identity){
        const key=(keep?"kept-":"private-")+identity
        if(others[key])return others[key]
        let made=null
        if(keep){
            const place=root.storagePath+"-"+identity,modern=Qt.createComponent("qrc:/linxterm/BrowserKeptProfile.qml")
            const settings={storageName:"LinXTerm-"+identity,persistentStoragePath:place,cachePath:place+"/cache",persistentCookiesPolicy:WebEngineProfile.AllowPersistentCookies}
            made=modern.status===Component.Ready?modern.createObject(root,settings).instance():otherKept.createObject(root,settings)
        }else made=otherPrivate.createObject(root)
        root.plainAgent(made);root.identify(made,identity)
        made.downloadRequested.connect(function(download){root.downloadRequested(download)})
        const all=Object.assign({},others);all[key]=made;others=all
        return made
    }
    function profile(keep,identity){
        if(identity && identity.length)return otherProfile(keep,identity)
        if(!keep)return privateProfile
        if(!keptProfile){
            const modern=Qt.createComponent("qrc:/linxterm/BrowserKeptProfile.qml")
            if(modern.status===Component.Ready){
                const made=modern.createObject(root,{storageName:"LinXTerm",persistentStoragePath:root.storagePath,cachePath:root.storagePath+"/cache",persistentCookiesPolicy:WebEngineProfile.AllowPersistentCookies})
                keptProfile=made.instance();root.plainAgent(keptProfile)
                keptProfile.downloadRequested.connect(function(download){root.downloadRequested(download)})
                keptModern=true
                blocker=blockerFactory.createObject(root,{profile:keptProfile})
                if(keptProfile.extensionManager)wireExtensions(keptProfile.extensionManager)
            }else keptProfile=keptFactory.createObject(root)
        }
        return keptProfile
    }
}
