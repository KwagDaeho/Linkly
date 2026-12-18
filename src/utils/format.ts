export const hexPid = (id: number) => {
  return `0x${id.toString(16).toUpperCase().padStart(4, "0")}`;
};
