# Совместимость

Проверено на Windows 11 Pro build 26300 x64 с Explorer и одним экраном 150%. Значки используют Segoe Fluent Icons, текст — Segoe UI. На других версиях Windows доступность глифов, счётчиков GPU и страниц параметров может отличаться. На системах с несколькими группами процессоров GetSystemTimes может учитывать только одну группу. При отсутствии счётчика GPU выводится прочерк.

Для нескольких мониторов предусмотрены независимые AppBar и общие данные. Проверен расчёт отрицательных координат. Физические экраны с разным DPI, отсоединение, полноэкранные игры, перезапуск Explorer и другие AppBar требуют отдельного прогона.

Список устройств и громкость используют MMDevice и IAudioEndpointVolume. Для назначения системного устройства используется недокументированный COM-интерфейс IPolicyConfig с проверкой ID. При несовместимости доступен переход к системным параметрам. Описание интерфейса сверено с [EarTrumpet](https://github.com/File-New-Project/EarTrumpet/blob/master/EarTrumpet/Interop/MMDeviceAPI/IPolicyConfig.cs).

Для сигнала используется [WLAN_REALTIME_CONNECTION_QUALITY](https://learn.microsoft.com/en-us/windows/win32/api/wlanapi/ns-wlanapi-wlan_realtime_connection_quality), при отсутствии — GetSignalBars. Доступность адресов параметров зависит от сборки [Windows](https://learn.microsoft.com/windows/apps/develop/launch/launch-settings). Статус Bluetooth при открытии обновляется по подключённым устройствам, для обновления списка в открытом окне предусмотрена кнопка ↻.
