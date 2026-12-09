!define TWIGCHAT_NOTIFICATION_KEY "Software\Classes\AppUserModelId\${BUNDLEID}"
!define TWIGCHAT_PROTOCOL_KEY "Software\Classes\twigchat"

!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr HKCU "${TWIGCHAT_NOTIFICATION_KEY}" "DisplayName" "${PRODUCTNAME}"
  WriteRegStr HKCU "${TWIGCHAT_NOTIFICATION_KEY}" "IconUri" "$INSTDIR\icons\icon.png"
  ; A stable stub CLSID enables Notification Center history.
  WriteRegStr HKCU "${TWIGCHAT_NOTIFICATION_KEY}" "CustomActivator" "{78D1BF34-0E6F-49FD-94D6-D405CB7119EB}"
  WriteRegStr HKCU "${TWIGCHAT_PROTOCOL_KEY}" "" "URL:Twigchat"
  WriteRegStr HKCU "${TWIGCHAT_PROTOCOL_KEY}" "URL Protocol" ""
  WriteRegStr HKCU "${TWIGCHAT_PROTOCOL_KEY}\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe"'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey HKCU "${TWIGCHAT_NOTIFICATION_KEY}"
  DeleteRegKey HKCU "${TWIGCHAT_PROTOCOL_KEY}"
!macroend
