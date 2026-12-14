# Privacy policy of XNOTIX

XNOTIX shows the notifications of your Android phone on your own Windows PC. It has no server, no account, no ads and no statistics. The people who make it never receive any of your data.

This applies to both parts, the widget for Windows and the app for Android, from version 1.0.0. Last changed on 14 December 2026.

## In short

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. You request it by pairing your phone with your PC. From then on, the phone sends its notifications to that PC, encrypted, inside your own network.

## What goes from your phone to your PC

- Each notification: the app's name and icon, the title and text, the time, and details such as whether it's ongoing. For chats also the last messages in it, and the picture of the person or group.
- The phone's maker and model, so the widget can say what it's connected to.
- When a notification is cleared on the phone.

The PC sends back which notifications you cleared there, and its name, so the app can say where your notifications show.

## How it's sent

- Only over your own network, directly between the two. Neither part contacts any other address on the internet.
- Encrypted with AES-256-GCM. The key comes from the pairing code, which your PC makes and your phone scans.
- If the PC has a new address, the phone asks for it in your network. That question holds no personal data, and only a PC with the same pairing code can give a valid answer.

## What's saved

| Where | What | How long |
|---|---|---|
| PC, in memory only | Your notifications, and a history of the last 200 | Until you quit the widget. You can turn the history off. |
| PC, `%APPDATA%\XNOTIX\settings.json` | Your settings, the names of the apps that have sent notifications, the phone's name, its last address, and the pairing code, encrypted for your Windows account | Until you delete it. Removing XNOTIX asks whether it should go too. |
| Phone, in the app's private storage | The address of your PC and the pairing code | Until you remove the app. It isn't part of Android's backups. |

Notifications are never written to a file. If you copy one, it's on the Windows clipboard like any other text. To draw the glass, the widget reads your desktop wallpaper, and that stays in memory too.

## What the phone app may do, and why

| Permission | Why |
|---|---|
| Read notifications | To send them to your PC. It's the purpose of the app. |
| Network | To reach your PC. |
| Camera | Only to scan the pairing code. The picture is never saved or sent. You can type the code instead. |
| Accessibility service **Stay connected** | So that Android leaves the app running. It asks for no events and isn't allowed to read the screen. |
| No battery limit, keep awake | So that notifications arrive while the phone sleeps. |
| Link with a device, for one-time codes | Optional. Android 15 and newer hide messages with codes from the app until you allow this. |

You can take each of them away again in Android's settings.

## What the setup program changes on your PC

It installs for your user only. With your permission, it adds a firewall rule that lets devices in your own network reach the widget on port 45871. Removing XNOTIX takes the rule away again.

## Other services

XNOTIX uses none. If you download it or report a problem on GitHub, GitHub's own [privacy statement](https://docs.github.com/site-policy/privacy-policies/github-privacy-statement) applies there. Please don't post your pairing code or real notifications in a report.

## Questions and changes

Ask in the [issues](https://github.com/sabbirdj/XNOTIX/issues). If this policy changes, the change shows in the [history of this file](https://github.com/sabbirdj/XNOTIX/commits/main/PRIVACY.md).
