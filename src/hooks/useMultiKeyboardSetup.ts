import { useState } from "react";

import { useHidHelper } from "@/hooks/useHidHelper";
import { publishToast } from "@/services/toastBus";

/** Setup flow shared by the settings section and the prompt: modal + install. */
export const useMultiKeyboardSetup = () => {
  const helper = useHidHelper();
  const [setupOpen, setSetupOpen] = useState(false);

  const startSetup = async () => {
    setSetupOpen(true);
    const status = helper.status;
    if (status !== null && status.driverInstalled && status.helperInstalled) {
      return;
    }
    const error = await helper.install();
    if (error !== null) {
      publishToast(error);
      setSetupOpen(false);
    }
  };

  return {
    ...helper,
    setupOpen,
    startSetup,
    closeSetup: () => setSetupOpen(false),
  };
};
