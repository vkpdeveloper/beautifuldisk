// Events for Google Tag Manager. Each one lands in the data layer under its
// name, with the details beside it, for the container to pass on.
type Events = {
  /** The install command was copied. On Linux this is the only way to install. */
  copy_install_command: { os: "mac" | "linux"; place: "hero" | "download_dialog" };
  /** The Mac disk image was downloaded. */
  download_dmg: { place: "hero" | "download_dialog" };
  /** The GitHub link in the download window was opened. */
  star_on_github: { place: "download_dialog" };
};

declare global {
  interface Window {
    dataLayer?: object[];
  }
}

export function track<Name extends keyof Events>(event: Name, details: Events[Name]) {
  window.dataLayer ??= [];
  window.dataLayer.push({ event, ...details });
}
