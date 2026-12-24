export const site = {
  description:
    "One dash away: Dashflow is an open-source launcher, window switcher and clipboard history for your Mac.",
  /** Set at the first release. Until then every download button leads to #get. */
  // SAFETY: only widens null to the type it has from the first release on.
  downloadUrl: null as string | null,
  github: "https://github.com/itslucadev/dashflow",
  name: "Dashflow",
  /** Polar's hosted customer portal. At the first release: the live organization's URL, and test: false. */
  portal: { test: true, url: "https://sandbox.polar.sh/dashflow-inc/portal" },
  /** Decided in docs/adr/0002. */
  price: { lifetime: "$34.99", yearly: "$14.99" },
  title: "Dashflow: launcher, window switcher and clipboard for Mac",
};
