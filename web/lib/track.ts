// Events for Google Tag Manager. Each one lands in the data layer under its
// name, with the details beside it, for the container to pass on.
export type Os = "mac" | "windows" | "linux";

type Events = {
  /** The install command was copied. On Linux this is the only way to install. */
  copy_install_command: { os: Os; place: "hero" | "download_dialog" };
  /** The Mac disk image was downloaded. */
  download_dmg: { place: "hero" | "download_dialog" };
  /** The Windows installer was downloaded. */
  download_exe: { place: "hero" };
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
