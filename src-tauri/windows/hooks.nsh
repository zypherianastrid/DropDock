!macro NSIS_HOOK_POSTINSTALL
  CreateDirectory "$LOCALAPPDATA\DropDock\Extensions"
  IfFileExists "$INSTDIR\extensions\*.*" 0 +3
    CopyFiles /SILENT "$INSTDIR\extensions\*.*" "$LOCALAPPDATA\DropDock\Extensions"
  ; Note: External Web Store registry auto-install keys (HKCU\Software\...\Extensions\<STORE_ID>)
  ; are only written by native_messaging.rs once a valid Chrome Web Store / Edge Add-ons / AMO ID is set.
  DeleteRegKey HKCU "Software\Google\Chrome\Extensions\ffdpjpdblnadfdbgdmmmlhkkjmoldegn"
  DeleteRegKey HKCU "Software\BraveSoftware\Brave-Browser\Extensions\ffdpjpdblnadfdbgdmmmlhkkjmoldegn"
  DeleteRegKey HKCU "Software\Chromium\Extensions\ffdpjpdblnadfdbgdmmmlhkkjmoldegn"
  DeleteRegKey HKCU "Software\Vivaldi\Extensions\ffdpjpdblnadfdbgdmmmlhkkjmoldegn"
  DeleteRegKey HKCU "Software\Opera Software\Opera Stable\Extensions\ffdpjpdblnadfdbgdmmmlhkkjmoldegn"
  DeleteRegKey HKCU "Software\Microsoft\Edge\Extensions\ffdpjpdblnadfdbgdmmmlhkkjmoldegn"
  DeleteRegValue HKCU "Software\Mozilla\Firefox\Extensions" "dropdock@dropdock.app"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\com.dropdock.host"
  DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\com.dropdock.host"
  DeleteRegKey HKCU "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.dropdock.host"
  DeleteRegKey HKCU "Software\Chromium\NativeMessagingHosts\com.dropdock.host"
  DeleteRegKey HKCU "Software\Vivaldi\NativeMessagingHosts\com.dropdock.host"
  DeleteRegKey HKCU "Software\Opera Software\Opera Stable\NativeMessagingHosts\com.dropdock.host"
  DeleteRegKey HKCU "Software\Mozilla\NativeMessagingHosts\com.dropdock.host"
  DeleteRegKey HKCU "Software\Google\Chrome\Extensions\ffdpjpdblnadfdbgdmmmlhkkjmoldegn"
  DeleteRegKey HKCU "Software\BraveSoftware\Brave-Browser\Extensions\ffdpjpdblnadfdbgdmmmlhkkjmoldegn"
  DeleteRegKey HKCU "Software\Chromium\Extensions\ffdpjpdblnadfdbgdmmmlhkkjmoldegn"
  DeleteRegKey HKCU "Software\Vivaldi\Extensions\ffdpjpdblnadfdbgdmmmlhkkjmoldegn"
  DeleteRegKey HKCU "Software\Opera Software\Opera Stable\Extensions\ffdpjpdblnadfdbgdmmmlhkkjmoldegn"
  DeleteRegKey HKCU "Software\Microsoft\Edge\Extensions\ffdpjpdblnadfdbgdmmmlhkkjmoldegn"
  DeleteRegValue HKCU "Software\Mozilla\Firefox\Extensions" "dropdock@dropdock.app"
  RMDir /r "$LOCALAPPDATA\DropDock\NativeMessaging"
  RMDir /r "$LOCALAPPDATA\DropDock\Extensions"
  Delete "$LOCALAPPDATA\DropDock\nm-token.key"
!macroend
