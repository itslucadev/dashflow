/**
 * Opens the launcher with its global shortcut, or a tool from it by its name, as a person does. The session
 * must leave out `bind: ["global-shortcuts"]`: only Exact's stand-in for them can be pressed by a drive.
 */
export const openLauncher = async (session, settle) => {
  const { globalShortcuts, slots } = await session.state();

  // A second press would put the open launcher away.
  if (!(slots.opened && slots.mode === "apps")) {
    const { ref } = globalShortcuts.find(({ id }) => id === "launcher");

    await session.tap(`@${ref}`);
    await settle();
  }
};

export const openTool = async (session, settle, id, name) => {
  await openLauncher(session, settle);
  await session.type("search", name);
  await settle();
  await session.tap(`entry-tool:${id}`);
  await settle();
};
