# Fixable Desktop App Privacy Policy

**Effective December 27th, 2026**

This policy relates to the Fixable Windows app. It does not relate to the Fixable website.

## Summary

- Fixable does not send any of the info that it reads from your PC to us.
- There is no ad, telemetry or analytics SDK and we do not sell your data.
- You do not need an account.
- The app can connect to the internet for the reasons outlined in [Network connections](#network-connections).

## Information Fixable Reads

In order to give you the functionality that you want Fixable needs to read:

- Info about your device (info, performance counters, hardware health)
- What’s installed on your machine and what starts up
- The places you choose
- The results of the repairs

Access is controlled by windows permissions and the functions that fixable provides. Some things may require you to approve via Windows UAC.

## Information Stored on Your PC

Your settings and some limited history are kept locally.

## Network Connections

### Updates

When checking for or downloading an update Fixable will contact GitHub’s Release API and download servers and their associated infrastructure. This means that your IP address, request headers and other connection details may be seen. Fixable does not add your inventory, files or fixes to these requests.

In **Software updates** you can control this:

| Setting | What happens? |
|---|---|
| Auto update check | This is optional and turned off by default for new settings, but old settings will be retained. |
| Auto update install | Another option - turning this on turns the above on too. |
| Manually check | Can be done anytime. |

If you turn off the auto update check then the update won’t get installed automatically. If you do not want to have any update requests then turn off both.

### Windows and Microsoft Services

- When you run repair commands like DISM it might contact Microsoft, Windows Update or whatever else is set up. This is done by Windows.
- Fixable gets its connection status from Windows and does not report back to a central place. Windows might do some checks itself.
- Fixable uses Microsoft Edge WebView2 and therefore has the same privacy settings.

### Links you open

Links to support, the repository or the Fixable website open in your browser, where that service's privacy practices apply. The website may use Firebase Hosting and Analytics; see its own privacy policy and controls.

## Your choices and removing Fixable

- Turn off optional features in **Settings**.
- Uninstall from Windows **Installed apps** or the **Fixable - Uninstall or Repair** shortcut.
- Preferences and history may remain on your PC after you uninstall.

### Links You Open

When you click links to Support, Repo’s or the Fixable site they will open up in your browser and their privacy practices apply. They may use Firebase for hosting and analytics please refer to their privacy policies and settings.

### Your Choices/Removing Fixable

* In Settings turn off any options.
* From within windows go to Installed Apps or use the shortcut Fixable - Uninstall or Repair. 
Preferences and History may be left behind on your PC when you uninstall.

### Support/Questions

For support contact the Maintainers via the [Fixable repo](https://github.com/Aidenthebest6789/Fixable). Please do not put any personal info in a GitHub issue. If you wish to report something privately follow the [security policy](SECURITY.md).

### Third Party Privacy Policies

* [GitHub](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)
* [Microsoft](https://privacy.microsoft.com/en-us/privacystatement)
* [Google Firebase](https://firebase.google.com/support/privacy)