package com.filedrop.app.net

import java.net.Inet4Address
import java.net.InetAddress
import java.net.NetworkInterface

object NetworkUtil {
    fun localPrivateAddress(): InetAddress? {
        val candidates = ArrayList<InetAddress>()
        runCatching {
            NetworkInterface.getNetworkInterfaces().toList().forEach { iface ->
                if (!iface.isUp || iface.isLoopback) return@forEach
                iface.inetAddresses.toList().forEach { address ->
                    if (address is Inet4Address && !address.isLoopbackAddress &&
                        (address.isSiteLocalAddress || address.isLinkLocalAddress)
                    ) {
                        candidates.add(address)
                    }
                }
            }
        }
        return candidates.firstOrNull { it.isSiteLocalAddress } ?: candidates.firstOrNull()
            ?: runCatching { InetAddress.getByName("127.0.0.1") }.getOrNull()
    }

    /**
     * Address assigned by the Tailscale VPN interface, if the official app is
     * connected. Android exposes it as a normal tun interface to applications,
     * so no VPN permission is needed here: FileDrop only reads the address.
     */
    fun tailnetAddress(): InetAddress? {
        var found: InetAddress? = null
        runCatching {
            NetworkInterface.getNetworkInterfaces().toList().forEach { iface ->
                if (!iface.isUp) return@forEach
                iface.inetAddresses.toList().forEach { address ->
                    if (address is Inet4Address && isTailnetV4(address)) {
                        found = address
                    }
                }
            }
        }
        return found
    }

    private fun isTailnetV4(address: InetAddress): Boolean {
        val bytes = address.address
        return (bytes[0].toInt() and 0xff) == 100 && (bytes[1].toInt() and 0xff) in 64..127
    }

    fun broadcastTargets(): List<InetAddress> {
        val targets = LinkedHashSet<InetAddress>()
        runCatching {
            NetworkInterface.getNetworkInterfaces().toList().forEach { iface ->
                if (!iface.isUp || iface.isLoopback) return@forEach
                iface.interfaceAddresses.forEach { entry ->
                    entry.broadcast?.let { targets.add(it) }
                }
            }
        }
        runCatching { targets.add(InetAddress.getByName("255.255.255.255")) }
        return targets.toList()
    }
}
