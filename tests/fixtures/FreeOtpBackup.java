// Generates test backups with Java's serialization and cryptography, as used by FreeOTP.
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.security.*;
import java.util.*;
import java.util.regex.*;
import javax.crypto.*;
import javax.crypto.spec.*;

public class FreeOtpBackup {
    static final String PASSWORD = "fixture password 🔑";
    static String quoted(String s) { return "\"" + s.replace("\\", "\\\\").replace("\"", "\\\"") + "\""; }
    static String encrypted(byte[] key, byte[] secret, String algorithm) throws Exception {
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.ENCRYPT_MODE, new SecretKeySpec(key, "AES"));
        cipher.updateAAD(algorithm.getBytes(StandardCharsets.UTF_8));
        return "{\"mCipherText\":" + Arrays.toString(cipher.doFinal(secret))
            + ",\"mParameters\":" + Arrays.toString(cipher.getParameters().getEncoded())
            + ",\"mCipher\":\"AES/GCM/NoPadding\",\"mToken\":" + quoted(algorithm) + "}";
    }
    static byte[] array(String json, String key) {
        Matcher m = Pattern.compile("\"" + key + "\"\\s*:\\s*\\[([^]]*)\\]").matcher(json);
        if (!m.find()) throw new IllegalArgumentException(key);
        String[] values = m.group(1).split(","); byte[] bytes = new byte[values.length];
        for(int i=0;i<values.length;i++) bytes[i]=Byte.parseByte(values[i].trim());
        return bytes;
    }
    static String string(String json, String key) {
        Matcher m=Pattern.compile("\""+key+"\"\\s*:\\s*\"([^\"]*)\"").matcher(json);
        if(!m.find()) throw new IllegalArgumentException(key); return m.group(1);
    }
    static byte[] decrypt(byte[] key, String json) throws Exception {
        AlgorithmParameters parameters=AlgorithmParameters.getInstance("GCM");
        parameters.init(array(json,"mParameters"));
        Cipher cipher=Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.DECRYPT_MODE,new SecretKeySpec(key,"AES"),parameters);
        cipher.updateAAD(string(json,"mToken").getBytes(StandardCharsets.UTF_8));
        return cipher.doFinal(array(json,"mCipherText"));
    }
    public static void main(String[] args) throws Exception {
        if(args[0].equals("verify")) {
            Map<?,?> map;
            try(var input=new ObjectInputStream(new FileInputStream(args[1]))) { map=(Map<?,?>)input.readObject(); }
            String master=(String)map.get("masterKey");
            var spec=new PBEKeySpec(PASSWORD.toCharArray(),array(master,"mSalt"),100000,256);
            byte[] derived=SecretKeyFactory.getInstance("PBKDF2WithHmacSHA512").generateSecret(spec).getEncoded();
            byte[] key=decrypt(derived,master);
            int count=0;
            for(var entry:map.entrySet()) {
                String id=(String)entry.getKey();
                if(id.equals("masterKey") || id.endsWith("-token"))continue;
                String wrapper=(String)entry.getValue();
                String encrypted=wrapper.substring(8,wrapper.length()-2).replace("\\\"","\"");
                byte[] secret=decrypt(key,encrypted);
                if(!Arrays.equals(secret,"12345678901234567890".getBytes(StandardCharsets.UTF_8)))throw new AssertionError("wrong secret");
                if(!map.containsKey(id+"-token"))throw new AssertionError("missing metadata");
                count++;
            }
            if(count!=2)throw new AssertionError("expected two tokens");
            System.out.println("Java successfully read and decrypted both exported tokens.");
            return;
        }
        byte[] salt=new byte[32], key=new byte[32];
        new SecureRandom().nextBytes(salt); new SecureRandom().nextBytes(key);
        var spec=new PBEKeySpec(PASSWORD.toCharArray(),salt,100000,256);
        byte[] derived=SecretKeyFactory.getInstance("PBKDF2WithHmacSHA512").generateSecret(spec).getEncoded();
        var map=new HashMap<String,String>();
        map.put("masterKey","{\"mEncryptedKey\":"+encrypted(derived,key,"AES")+",\"mAlgorithm\":\"PBKDF2withHmacSHA512\",\"mIterations\":100000,\"mSalt\":"+Arrays.toString(salt)+"}");
        for(String type:List.of("TOTP","HOTP")) {
            String id=UUID.randomUUID().toString();
            map.put(id,"{\"key\":"+quoted(encrypted(key,"12345678901234567890".getBytes(StandardCharsets.UTF_8),"HmacSHA1"))+"}");
            map.put(id+"-token","{\"algo\":\"SHA1\",\"issuerExt\":\"Example 🔐\",\"label\":\"alice@example.com\",\"period\":30,\"digits\":6,\"type\":"+quoted(type)+",\"counter\":42}");
        }
        try(var output=new ObjectOutputStream(new FileOutputStream(args[1]))) {output.writeObject(map);}
    }
}
