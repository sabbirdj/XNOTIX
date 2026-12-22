# Privacy policy of XNOTIX

XNOTIX shows the notifications of your Android phone on your own PC with Windows or Linux. Your notifications never go through a server. There's no account, there are no ads and no statistics about you.

This applies to both parts, the widget for Windows or Linux and the app for Android, from version 1.2.12. Last changed on 22 December 2026.

## In short

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. You request it by pairing your phone with your PC. From then on, the phone sends its notifications to that PC, encrypted, inside your own network.

Both parts can also look for new versions on the project's website, but only if you say yes to that. See [Updates](#updates). The phone app has no accessibility service of its own, and can read the screen only with the optional [add-on for Truecaller](#the-add-on-for-truecaller), and only Truecaller's window.

## What goes from your phone to your PC

- Each notification: the app's name and icon, the title and text, the time, and details such as whether it's ongoing. For chats also the last messages in it, and the picture of the person or group.
- While a call rings: what its notification says, such as the caller's name or number and picture. Never the sound of a call.
- With the add-on for Truecaller: the name that Truecaller shows for a caller who isn't in your contacts.
- The phone's maker and model, so the widget can say what it's connected to, and the app's version, so it can say when the app is too old.
- When a notification is cleared on the phone.

The PC sends back which notifications you cleared there, whether you pressed **Decline** or **Silence** for a call, and its name, so the app can say where your notifications show.

## How it's sent

- Only over your own network, directly between the two. Your notifications never go to the internet.
- Only when there's something new. The phone connects to your PC, sends it and hangs up a few seconds later. If you clear something on the PC while the phone sleeps, the PC sends it a small signal, so that it connects. That signal holds no personal data, and only a PC with the same pairing code can make it.
- Encrypted with AES-256-GCM. The key comes from the pairing code, which your PC makes and your phone scans.
- If the PC has a new address, the phone asks for it in your network. That question holds no personal data, and only a PC with the same pairing code can give a valid answer.

## Updates

The setup program on Windows and the step **Look for updates** on the phone ask whether XNOTIX may look for new versions. On Linux it doesn't, until you switch that on. Until you say yes, or click **Check now** or **Check for updates** yourself, it contacts no address on the internet. You can turn it off again at any time, on the PC under **Updates** in the control center.

- **When:** once a day, and when you ask for it. A new version is only downloaded and installed after you click **Install it** or **Update**.
- **What it sends:** whether it's the Windows, Linux or Android part, and the version you have. Nothing about you, your devices or your notifications.
- **To whom:** xeroxviper.tech, the website of this project. The connection is encrypted with HTTPS. Like every website, it sees the address your internet connection has. It doesn't save it.
- **What the website saves:** one number for each file and day, which says how often it was downloaded and how many of those were updates.
- **Who runs the website's computers:** [Vercel](https://vercel.com/legal/privacy-policy) for the pages, and [Cloudflare](https://www.cloudflare.com/privacypolicy/) for the files. They may keep technical records for a while, as their own policies say.

If you have the add-on for Truecaller, an update of the phone app also downloads the add-on for the new version, from GitHub (see below).

XNOTIX only installs a new version that's signed with the project's own key, so nobody can slip you another program on the way.

## The add-on for Truecaller

It's optional, and not part of the app until you add it with **Get it** in the step **Names from Truecaller**. That step only shows up when Truecaller is on your phone.

- **Where it comes from:** the release of your version of XNOTIX on GitHub, from github.com and GitHub's servers for files. The app asks for that one file and sends nothing else. Android asks you before it installs the add-on, and only takes it with the project's signature.
- **What it may do:** it brings its own accessibility service, **XNOTIX: names from Truecaller**, which you turn on yourself in Android's settings. Such a service could read the screen. This one only looks while a number rings that isn't in your contacts, for at most two minutes, and only at windows that belong to Truecaller. From their text it takes the caller's name, after checking that the number in them is the one that rings.
- **Where the name goes:** only to your PC, as part of the call, the same way as the rest of the call's notification. The phone keeps it in memory until the call ends and never saves it. XNOTIX never talks to Truecaller's servers, and doesn't tell Truecaller anything.
- **How to stop it:** tap the step again and choose **Turn off** or **Remove add-on**, or turn the service off in Android's accessibility settings.

The add-on isn't made by Truecaller. What Truecaller itself does with your calls is in its own privacy policy.

## What's saved

| Where | What | How long |
|---|---|---|
| PC, in memory only | Your notifications, and a history of the last 200 | Until you quit the widget. You can turn the history off. |
| PC, `%APPDATA%\XNOTIX\settings.json` | Your settings, the names of the apps that have sent notifications, the phone's name, its last address, whether it looks for updates and when it last did, and the pairing code, encrypted for your Windows account. If the file gets damaged, a copy of it stays next to it as `settings.damaged`. | Until you delete it. Removing XNOTIX asks whether to keep it. Removing it with `--silent` deletes it, unless you add `--keep-settings`. |
| Linux, `~/.config/XNOTIX/settings.json` | The same. Only your user may open this file, but the pairing code in it isn't encrypted, because Linux has nothing for that on every desktop. | Until you delete it. `xnotix --uninstall` asks whether to keep it. Removing the `.deb` leaves it there. |
| Phone, in the app's private storage | The address of your PC, the pairing code, whether the app looks for updates and when it last did, when your PC last answered, and what's new in the next version. During a call that you silenced: that the ringtone has to come back afterwards. | Until you remove the app. It isn't part of Android's backups. |

Notifications are never written to a file. If you copy one, it's on the clipboard like any other text. To draw the glass, the widget reads your desktop wallpaper, and that stays in memory too.

## What the phone app may do, and why

| Permission | Why |
|---|---|
| Read notifications | To send them to your PC. It's the purpose of the app. |
| Network | To reach your PC, and to look for updates if you want that. |
| Camera | Only to scan the pairing code. The picture is never saved or sent. You can type the code instead. |
| Accessibility service **XNOTIX: names from Truecaller** | Only with the add-on, and only if you turn it on. To read the caller's name in Truecaller's window, as [above](#the-add-on-for-truecaller). |
| No battery limit, keep awake | So that notifications arrive while the phone sleeps. It's awake only for the seconds that sending takes. |
| Install apps | Only for new versions of XNOTIX itself and its add-on. Android asks you for this permission before the first update, and again before each one is installed. |
| Show notifications | Only to say that there's a new version, or that it's in. Asked after you turn on **Look for updates**. |
| Make and manage phone calls | Optional, for the step **Decline calls**. Only to decline a call that's ringing, when you press **Decline** on your PC. The app never calls anyone and can't hear your calls. |
| Vibrate | Only to end the vibration of a call that you silence on your PC. |
| Link with a device, for one-time codes | Optional. Android 15 and newer hide messages with codes from the app until you allow this. |

You can take each of them away again in Android's settings.

## What installing changes on your PC

The setup program for Windows installs for your user only. With your permission, it adds a firewall rule that lets devices in your own network reach the widget on port 45871. Removing XNOTIX takes the rule away again.

In the version for the Microsoft Store, Windows installs, updates and removes XNOTIX, so that version never asks the project's website for updates. Windows adds the firewall rule for the same port by itself. That rule can't be limited to your own network, so the widget hangs up on everybody outside of it. Windows keeps the settings in the app's own folder and deletes them when you remove XNOTIX. Only if you had XNOTIX from the setup program before, it goes on with those settings, and they stay.

On Linux, the `.deb` belongs to the whole system, and the `.tar.gz` installs for your user only. Neither changes a firewall.

## Other services

Apart from the website for updates, and GitHub for the add-on if you get it, XNOTIX uses none. If you download it or report a problem on GitHub, GitHub's own [privacy statement](https://docs.github.com/site-policy/privacy-policies/github-privacy-statement) applies there. Please don't post your pairing code or real notifications in a report.

## Questions and changes

Ask in the [issues](https://github.com/sabbirdj/XNOTIX/issues). If this policy changes, the change shows in the [history of this file](https://github.com/sabbirdj/XNOTIX/commits/main/PRIVACY.md).
