import React from 'react';
import {LiveProvider} from './live';
import Kitchen from './Kitchen';

/** Stand-alone kitchen display for a screen in the kitchen (/?kitchen=1). */
export default function KitchenScreen() {
  return <LiveProvider><div className="kitchen-screen"><Kitchen standalone/></div></LiveProvider>;
}
