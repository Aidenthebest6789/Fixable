# Fixable desktop application privacy policy

Effective December 27, 2026. This policy describes the Windows application, not the separately hosted website.

Fixable reads local device information, performance counters, installed applications, startup entries, selected storage paths, hardware health and repair-command results to provide the functions you choose. Local preferences and bounded activity/history are stored on your PC. Fixable does not send that information to its maintainers, advertise, sell user data, or include a desktop telemetry/analytics SDK. Access to files is limited by Windows permissions and the application's supported operations. Certain administrative actions request Windows UAC consent.

## Network requests and choices

- Checking for updates or downloading an update contacts GitHub's release API and download servers (including their delivery infrastructure). These services may receive your IP address, request headers, and ordinary connection information. The app does not attach your hardware inventory, file contents or repair output to update requests.
- Automatic update checks are optional and off by default for new settings. Existing explicit update preferences are retained. Manage checks in Software updates. You can manually check at any time. Automatic update installation is a separate, opt-in preference that enables automatic checks; disabling automatic checks pauses automatic installation. Turn both off to avoid automatic update-related network requests.
- User-initiated Windows maintenance commands (for example DISM repair) may contact Microsoft services or your configured Windows Update/repair source. That activity is performed by Windows, not Fixable telemetry.
- Connection status is read from Windows. Fixable does not independently send diagnostic data to a remote monitoring service. Windows itself can perform connectivity probes, and Microsoft Edge WebView2 is a Windows runtime subject to its own privacy settings.
- Opening links to support, the repository or the Fixable website opens the service you chose in a browser. The separate website may use Firebase Hosting/Analytics; consult its own published privacy policy and controls. GitHub issue reports are public unless submitted through a private reporting option; avoid sharing personal information.

Third-party privacy policies: [GitHub](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement), [Microsoft](https://privacy.microsoft.com/en-us/privacystatement), [Google/Firebase](https://firebase.google.com/support/privacy).

## Control and removal

No user account is required for the desktop app. Use Settings to disable optional features. Uninstall from Windows Installed apps or the Fixable - Uninstall or Repair shortcut. User preferences and history may remain locally after removal. For questions, contact the project maintainers via the [repository](https://github.com/Aidenthebest6789/Fixable). Do not publish diagnostic files with personal information.
