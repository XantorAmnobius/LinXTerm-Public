import QtQuick
import app.linxterm
Item {
    id:main
    // A setup program opens the install window instead of the workspace, and nothing is loaded.
    readonly property bool installing:Qt.application.arguments.includes("--install-wizard")
    SessionManager {id:manager}
    WorkspaceHub {id:hub;manager:manager}
    // The install window belongs to the manager, as workspace windows belong to the hub. A window
    // inside an item, as in a Loader here, waits for that item's window before it shows (Qt 6.7 and
    // later), and this item has none, so the install window never appeared.
    Component {id:wizardFactory;InstallWizard {}}
    // Signing in first, where Configuration, Security asks for it: the workspace opens only after.
    Component {id:signInFactory;AppLockWindow {}}
    Component.onCompleted:{
        if(installing){wizardFactory.createObject(manager,{manager:manager});return}
        manager.load()
        const start=JSON.parse(manager.action("lock_start","{}"))
        if(start.ok && start.value.required){
            const window=signInFactory.createObject(manager,{manager:manager,state:start.value.state || {},problem:start.value.problem || "",reason:"start"})
            window.unlocked.connect(function(){window.hide();window.destroy();hub.initialize()})
            return
        }
        hub.initialize()
    }
}
