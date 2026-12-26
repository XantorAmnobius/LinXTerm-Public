#!/usr/bin/env bash
set -euo pipefail
sudo apt-get install libqt6quickcontrols2-6 libqt6svg6 qt6-qpa-plugins qt6-wayland qml6-module-qtquick qml6-module-qtquick-controls qml6-module-qtquick-dialogs qml6-module-qtquick-templates qml6-module-qtquick-layouts qml6-module-qtquick-window qml6-module-qtqml qml6-module-qtqml-workerscript fonts-dejavu-core openssh-client iproute2 iputils-ping procps libdbus-1-3 libfreerdp3-3 libfreerdp-client3-3 libwinpr3-3
# The browser tab's engine is large, so it is optional.
if [[ "${1:-}" == --browser ]]; then sudo apt-get install qml6-module-qtwebengine qml6-module-qtwebchannel qml6-module-qtpositioning; fi
