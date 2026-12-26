#ifndef LINXTERM_RDP_LINUX_H
#define LINXTERM_RDP_LINUX_H
#include <QQmlApplicationEngine>
#include <QString>
// FreeRDP draws the desktop here on Linux and on a Mac; Windows has a control of its own.
#if defined(Q_OS_LINUX) || defined(Q_OS_MACOS)
#define LINXTERM_FREERDP
#endif
#ifdef LINXTERM_FREERDP
QString linux_rdp_action(const QString& command, const QString& payload, const QString& password);
void initialize_rdp_images(QQmlApplicationEngine& engine);
#else
inline void initialize_rdp_images(QQmlApplicationEngine&) {}
#endif
#endif
