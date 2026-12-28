# Noctur on a Remnawave subscription page

Noctur works with Remnawave subscriptions as they are:

- The panel's default response rules send it a mihomo profile.
- It sends the HWID headers, so the device limit works.
- The **Add subscription** button opens Noctur through a `noctur://` link.

## Add Noctur to your page

Made for Remnawave 3.4 and subscription page 8.0.1. Older versions of the page may not show the **Copy link** button. You need Python 3 on your computer.

1. In the panel, open your subpage config and click **Download config**. Keep this file as a backup.
2. Get [`add-noctur.py`](./add-noctur.py) and [`noctur.json`](./noctur.json) and put them in one folder.
3. Run the script on the downloaded file:

   ```bash
   python3 add-noctur.py subpage-<uuid>.json
   ```

4. In the panel, click **Import config**, choose the new file ending in `-noctur.json`, and select **Full import**.
5. Save, then restart the subscription page container.

The script adds Noctur after your other apps on Windows, macOS and Linux and changes nothing else. The texts are in English, Russian and Chinese. Other languages of your page get the English text, which you can edit in the panel.
