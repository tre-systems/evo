// Works out the hall's response away from the picture. See hall.js.

import { hallChannel } from "./hall.js";

self.onmessage = ({ data: sampleRate }) => {
  const channels = [0, 1].map((ear) => hallChannel(sampleRate, ear));
  self.postMessage(channels, channels.map((channel) => channel.buffer));
};
