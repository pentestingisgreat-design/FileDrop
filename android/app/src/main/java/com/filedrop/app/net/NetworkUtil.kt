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
