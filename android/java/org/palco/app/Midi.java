package org.palco.app;

import android.app.Activity;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.content.Context;
import android.media.midi.MidiDevice;
import android.media.midi.MidiDeviceInfo;
import android.media.midi.MidiInputPort;
import android.media.midi.MidiManager;
import android.media.midi.MidiOutputPort;
import android.media.midi.MidiReceiver;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import java.util.ArrayList;
import java.util.List;

/**
 * MIDI through Android's MIDI service: every connected device (USB, or a
 * Bluetooth MIDI device already paired) is opened; what it plays comes back
 * to the app (to turn pages), and the app can send program changes and other
 * messages to it when a song opens.
 */
public class Midi {
    static native void onMidi(byte[] data);

    static MidiManager mm;
    static final List<MidiInputPort> outs = new ArrayList<MidiInputPort>();
    static final List<MidiDevice> open = new ArrayList<MidiDevice>();
    static final List<String> names = new ArrayList<String>();
    static final List<Integer> seen = new ArrayList<Integer>();

    static final MidiReceiver in = new MidiReceiver() {
        @Override
        public void onSend(byte[] msg, int offset, int count, long timestamp) {
            byte[] b = new byte[count];
            System.arraycopy(msg, offset, b, 0, count);
            onMidi(b);
        }
    };

    static String nameOf(MidiDeviceInfo info) {
        Bundle p = info.getProperties();
        String n = p.getString(MidiDeviceInfo.PROPERTY_NAME);
        if (n == null) n = p.getString(MidiDeviceInfo.PROPERTY_PRODUCT);
        return n == null ? "MIDI" : n;
    }

    static void openDevice(final MidiDeviceInfo info) {
        synchronized (seen) {
            if (seen.contains(info.getId())) return;
            seen.add(info.getId());
        }
        mm.openDevice(info, new MidiManager.OnDeviceOpenedListener() {
            public void onDeviceOpened(MidiDevice d) {
                if (d == null) return;
                synchronized (open) {
                    open.add(d);
                    names.add(nameOf(info));
                }
                for (MidiDeviceInfo.PortInfo p : info.getPorts()) {
                    if (p.getType() == MidiDeviceInfo.PortInfo.TYPE_OUTPUT) {
                        MidiOutputPort o = d.openOutputPort(p.getPortNumber());
                        if (o != null) o.connect(in);
                    } else {
                        MidiInputPort i = d.openInputPort(p.getPortNumber());
                        if (i != null) synchronized (outs) { outs.add(i); }
                    }
                }
            }
        }, new Handler(Looper.getMainLooper()));
    }

    /** Open every MIDI device now and when one is plugged in. False without MIDI. */
    public static boolean start(Activity a) {
        if (mm != null) return true;
        try {
            mm = (MidiManager) a.getSystemService(Context.MIDI_SERVICE);
        } catch (Throwable t) {
            mm = null;
        }
        if (mm == null) return false;
        for (MidiDeviceInfo info : mm.getDevices()) openDevice(info);
        mm.registerDeviceCallback(new MidiManager.DeviceCallback() {
            public void onDeviceAdded(MidiDeviceInfo info) {
                openDevice(info);
            }
        }, new Handler(Looper.getMainLooper()));
        return true;
    }

    /** Open the paired Bluetooth devices as MIDI (those that are MIDI answer). */
    public static void bluetooth(Activity a) {
        if (mm == null) return;
        if (android.os.Build.VERSION.SDK_INT >= 31
                && a.checkSelfPermission("android.permission.BLUETOOTH_CONNECT") != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            a.requestPermissions(new String[] {"android.permission.BLUETOOTH_CONNECT"}, 7);
            return;
        }
        try {
            BluetoothAdapter ad = BluetoothAdapter.getDefaultAdapter();
            if (ad == null) return;
            for (BluetoothDevice dev : ad.getBondedDevices()) {
                mm.openBluetoothDevice(dev, new MidiManager.OnDeviceOpenedListener() {
                    public void onDeviceOpened(MidiDevice d) {
                        if (d == null) return;
                        synchronized (open) {
                            open.add(d);
                            names.add(nameOf(d.getInfo()));
                        }
                        for (MidiDeviceInfo.PortInfo p : d.getInfo().getPorts()) {
                            if (p.getType() == MidiDeviceInfo.PortInfo.TYPE_OUTPUT) {
                                MidiOutputPort o = d.openOutputPort(p.getPortNumber());
                                if (o != null) o.connect(in);
                            } else {
                                MidiInputPort i = d.openInputPort(p.getPortNumber());
                                if (i != null) synchronized (outs) { outs.add(i); }
                            }
                        }
                    }
                }, new Handler(Looper.getMainLooper()));
            }
        } catch (Throwable t) {
        }
    }

    public static void send(byte[] data) {
        synchronized (outs) {
            for (MidiInputPort p : outs) {
                try {
                    p.send(data, 0, data.length);
                } catch (Exception e) {
                }
            }
        }
    }

    /** Names of the keyboards plugged in or paired; a page-turn pedal is one of them. */
    public static String keyboards() {
        StringBuilder b = new StringBuilder();
        for (int id : android.view.InputDevice.getDeviceIds()) {
            android.view.InputDevice d = android.view.InputDevice.getDevice(id);
            if (d == null || d.isVirtual()) continue;
            if (!d.supportsSource(android.view.InputDevice.SOURCE_KEYBOARD)) continue;
            if (android.os.Build.VERSION.SDK_INT >= 29 && !d.isExternal()) continue;
            b.append(d.getName()).append('\n');
        }
        return b.toString();
    }

    public static String devices() {
        StringBuilder b = new StringBuilder();
        synchronized (open) {
            for (String n : names) b.append(n).append('\n');
        }
        return b.toString();
    }
}
